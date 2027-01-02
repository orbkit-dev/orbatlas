//! The command line over atlas-app (ATL-5.11): ps4-abi's `ingest` (as `measure`), `validate`,
//! `check`, `generate`, `manuals`, `libc-report`, `site` and `store`, and (ATL-7.9)
//! `external-ps4libdoc`, `external-ps5rs`, `external-freebsd-man`, `ingest-klog` and `hints`, and (ATL-9.3) `resave`, and `notes` (a person's notes on functions, read only), read one way ([`args`]) and
//! run by `atlas_app::commands`. Nothing here reads a file of its own.
#![forbid(unsafe_code)]

mod args;
mod describe;
mod mcp;

use std::path::PathBuf;

use args::{parse, Parsed, Spec};
use atlas_app::commands::check::Check;
use atlas_app::commands::external::{FreebsdMan, Ps4libdoc, Ps5rs};
use atlas_app::commands::generate::Generate;
use atlas_app::commands::hints::Hints;
use atlas_app::commands::in_project::InProject;
use atlas_app::commands::klog::IngestKlog;
use atlas_app::commands::measure::Measure;
use atlas_app::commands::store::StoreCommand;
use atlas_app::commands::{Io, Locator, USAGE as USAGE_CODE};

const USAGE: &str = "usage:
  atlas-cli describe [--pass first|doc] <library|set> [--model <id>] [--describe-config <file>] --branch <prefix> --worktree <dir>
                 --author-email <email> --remote <remote> [--base <branch>] [--limit N]
                 [--functions-per-batch N] [--max-refusals N] [--timeout-seconds N] [--project <dir>]
                 [--confidence-threshold <0..1>] [--escalate-through <model>]...
                 [--escalate-with <model>] [--max-tool-calls N] [--escalation-max-refusals N]
                 [--platform <ps4|ps5>] [--firmware <fw>]
                 Describe through the submission gate; commit per function and open batch PRs
  atlas-cli describe --dry-run <library> <function> --model <OpenRouter model id> [--project <dir>]
                 [--platform <ps4|ps5>] [--firmware <fw>]
                 one hosted model conversation, parsed JSON on stdout; tokens and cache hits on
                 stderr; OPENROUTER_API_KEY from the environment; no project writes (docs/describe.md)
  atlas-cli mcp --project <dir> [--rw] [--platform <ps4|ps5>] [--firmware <fw>]
                 MCP over stdio; --rw enables submit_function and saving (docs/mcp.md)
  atlas-cli measure --image <elf> --library <name> [--out <dir> | --stdout]
                [--module <name>] [--firmware <text>] [--source-path <path>] [--platform <p>]
                [--import-return placeholder|zero|negative] [--budget INSNS]
                [--kernel-arity-from <syscalls.master> --kernel-arity-commit <freebsd commit>]
                [--callers <dir of caller images> --callers-name <how the corpus is named>]
                [--other-image <elf>]... [--system-image <elf>]... [--no-cache]
                 one image of a library into measured/<platform>/<library>/, a file per kind of
                 fact (docs/measure.md); --stdout writes the document they assemble into; the
                 caller sweep resumes from $ORBATLAS_SWEEP_CACHE, else ~/.cache/ps4-abi-sweep,
                 unless --no-cache
  atlas-cli measure --library <name> [--platform <p>] [--firmware <fw>] [--out <dir> | --stdout]
                [--check] [--no-cache]
                 in a project: the library's inputs found in orbatlas.toml and the store
                 (docs/measure.md), measured as the form above measures them; the platform
                 the project's (PS4 unless it needs only another's), into
                 measured/<platform>/<library>/
  atlas-cli measure --all [--out <dir>] [--check] [--no-cache]
                 in a project: every file of measured/ whose digest is not this orbatlas's made
                 again, every platform store.needs names a firmware of, the others kept;
                 --check measures every file, compares and writes nothing
  atlas-cli measure --all --kind reach [--out <dir>] [--check]
                 the same of every library's reach.json alone: what the code reaches through
                 each argument, read from the images in a minute
  atlas-cli validate [--measured] <file or library directory>...
  atlas-cli check <names.yaml> [<measured/p/lib/>] [--hardware <measured/p/hardware/lib.json>]
                [--corpus <measured/p/callers/id/lib/>]... [--no-corpora] [--no-hardware]
                [--older <measured/p/firmware/fw/lib/>]... [--store <dir> | --no-store]
  atlas-cli check <annotations/platform/fw/lib.yaml> [<measured/p/lib/>] [--store <dir> | --no-store]
                 a source read in a caller corpus, and an error code's name in Sony's image, is held
                 to the store (named, else $ORBATLAS_STORE or the configuration's); without one
                 it is said not verified
                 reads external/ps4libdoc and external/freebsd-man in the working directory
  atlas-cli generate [--library <name>]... [--out <dir>] [--measured <dir>] [--names <dir>]
                   [--external <dir>] [--freebsd-man <dir>] [--check]
  atlas-cli manuals [--out <dir>] [--measured <dir>] [--names <dir>] [--external <dir>]
                  [--freebsd-man <dir>] [--check]
  atlas-cli libc-report [--out <file>] [--measured <dir>] [--external <dir>] [--check]
  atlas-cli site --out <dir> [--measured <dir>] [--names <dir>] [--external <dir>]
               [--freebsd-man <dir>] [--include <dir>] [--check]
  atlas-cli external-ps4libdoc [<ps4libdoc's bare clone>] [--out <dir>] [--check]
                 the clone is the pinned one cargo xtask bootstrap fetched, unless named
  atlas-cli external-ps5rs [--out <dir>] [--measured <dir>] [--external <external/ps4libdoc>] [--check]
                 external/ps5rs: the names the pinned ps5rs list gives the exports of measured/'s
                 libraries, on every platform, that ps4libdoc does not name; run it again after a
                 library is added. The list is the one cargo xtask bootstrap fetched
  atlas-cli external-freebsd-man [--out <dir>] [--names <dir>] [--measured <dir>]
                               [--external <dir>] [--check]
  atlas-cli ingest-klog [<hardware dir>] [--out <measured/ps4/hardware>] [--external <dir>]
                      [--raw <dir of raw captures>] [--cut-from <dir of raw captures>] [--check]
                 the runs in <hardware dir>/ps5 are a PS5's: theirs go to ps5/hardware beside
                 ps4/hardware, and their functions are held to measured/ps5/<lib>/core.json
                 --cut-from cuts every klog again from its raw capture, the user ids masked
                 (docs/klog-cut.md), then holds it to it
                 --raw is the store's hardware/: a value known from a module's file is held to the
                 file in that store (docs/hardware-schema.md)
  atlas-cli hints --library <name> --callers <dir>... [--out <file>] [--measured <dir>]
                [--external <dir>]
                 into ~/.cache/ps4-abi-hints/<library>.json unless --out, where the desktop reads them
  atlas-cli names-report <firmware dir of the store> [--root <dir>]
                 every export of every image under it, counted by the list naming it: names/,
                 external/ps4libdoc and external/ps5rs (in --root, else the working directory),
                 the pinned sce_symbols, none; counts only, and a NID two lists name differently
  atlas-cli migrate-structure-ids <names.yaml|annotations.yaml>...
                 assign missing persistent structure IDs, preserving every other byte
  atlas-cli resave (in a project)
                 every names/, annotations/ and sets/ file and every run's record under hardware/
                 written again under orbatlas's schema names: names/ and annotations/ through the
                 desktop's save, held to check; a set and a record by its schema line alone
  atlas-cli fill-reading-fingerprints [--platform <ps4|ps5>] [--library <name>] [--dry-run]
                 (in a project) every saved reason of a variable that has no fingerprint, and whose
                 variable the current C has, given its fingerprint; nothing else of a file changes. A
                 reason whose variable is gone stays as it is, one with a fingerprint too. Counts
                 what was filled, left, already had one and could not be read; --dry-run writes
                 nothing. A name that passed to another variable before this ran cannot be noticed
  atlas-cli notes [--library <name>] [--json] (in a project)
                 every function with a note of yours, read only: its platform, library, name,
                 ready or not, and the note whole; --json the same as an array
  atlas-cli identity [--measured <dir>] [--platform <p>] [--library <name> | --image <dir> |
                   --class <id>]
                 the same code across images (decision-31), read only: every class of
                 measured/<platform>/identity/classes.json; a library's or an image's functions
                 with their class, level and differences; a class's members by level
  atlas-cli kernel --syscall <nr> [--platform <p>]
                 measured stubs, inline sites, stub calls and importers' sites from the store;
                 direct callers upward to exports or roots, at most eight edges; read only
  atlas-cli store init <dir>
  atlas-cli store add-firmware <dump> --platform <p> --firmware <fw>
  atlas-cli store add-callers <dir> [--id <id>] [--platform <p>]
  atlas-cli store add-hardware <log>
  atlas-cli store list | verify | path
                 the store is $ORBATLAS_STORE, else store = \"<path>\" in
                 ~/.config/orbatlas/config.toml (docs/project-file.md)";

const MEASURE: Spec = Spec {
    name: "measure",
    switches: &["--stdout", "--no-cache", "--all", "--check"],
    values: &[
        "--image",
        "--library",
        "--out",
        "--module",
        "--firmware",
        "--platform",
        "--source-path",
        "--budget",
        "--kernel-arity-from",
        "--kernel-arity-commit",
        "--callers",
        "--callers-name",
        "--import-return",
        "--kind",
    ],
    repeated: &["--other-image", "--system-image"],
    exclusive: &[
        ("--out", "--stdout"),
        ("--all", "--library"),
        ("--all", "--image"),
        ("--check", "--stdout"),
        ("--kind", "--library"),
        ("--kind", "--image"),
    ],
    positional: (0, 0),
};

/// The flags only the per-image form takes: in a project, what they say is found.
const PER_IMAGE: &[&str] = &[
    "--module",
    "--source-path",
    "--budget",
    "--kernel-arity-from",
    "--kernel-arity-commit",
    "--callers",
    "--callers-name",
    "--import-return",
];
const VALIDATE: Spec = Spec {
    name: "validate",
    switches: &["--measured"],
    values: &[],
    repeated: &[],
    exclusive: &[],
    positional: (1, usize::MAX),
};
const CHECK: Spec = Spec {
    name: "check",
    switches: &["--no-corpora", "--no-hardware", "--no-store"],
    values: &["--hardware", "--store"],
    repeated: &["--corpus", "--older"],
    exclusive: &[
        ("--no-corpora", "--corpus"),
        ("--no-hardware", "--hardware"),
        ("--no-store", "--store"),
    ],
    positional: (1, 2),
};
const GENERATE: Spec = Spec {
    name: "generate",
    switches: &["--check"],
    values: &[
        "--out",
        "--measured",
        "--names",
        "--external",
        "--freebsd-man",
    ],
    repeated: &["--library"],
    exclusive: &[],
    positional: (0, 0),
};
const MANUALS: Spec = Spec {
    name: "manuals",
    switches: &["--check"],
    values: &[
        "--out",
        "--measured",
        "--names",
        "--external",
        "--freebsd-man",
    ],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const NAMES_REPORT: Spec = Spec {
    name: "names-report",
    switches: &[],
    values: &["--root"],
    repeated: &[],
    exclusive: &[],
    positional: (1, 1),
};
const LIBC_REPORT: Spec = Spec {
    name: "libc-report",
    switches: &["--check"],
    values: &["--out", "--measured", "--external"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const SITE: Spec = Spec {
    name: "site",
    switches: &["--check"],
    values: &[
        "--out",
        "--measured",
        "--names",
        "--external",
        "--freebsd-man",
        "--include",
    ],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const EXTERNAL_PS4LIBDOC: Spec = Spec {
    name: "external-ps4libdoc",
    switches: &["--check"],
    values: &["--out"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 1),
};
const EXTERNAL_PS5RS: Spec = Spec {
    name: "external-ps5rs",
    switches: &["--check"],
    values: &["--out", "--measured", "--external"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const EXTERNAL_FREEBSD_MAN: Spec = Spec {
    name: "external-freebsd-man",
    switches: &["--check"],
    values: &["--out", "--names", "--measured", "--external"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const INGEST_KLOG: Spec = Spec {
    name: "ingest-klog",
    switches: &["--check"],
    values: &["--out", "--external", "--raw", "--cut-from"],
    repeated: &[],
    exclusive: &[("--cut-from", "--check")],
    positional: (0, 1),
};
const HINTS: Spec = Spec {
    name: "hints",
    switches: &[],
    values: &["--library", "--out", "--measured", "--external"],
    repeated: &["--callers"],
    exclusive: &[],
    positional: (0, 0),
};
const STRUCTURE_IDS: Spec = Spec {
    name: "migrate-structure-ids",
    switches: &[],
    values: &[],
    repeated: &[],
    exclusive: &[],
    positional: (1, usize::MAX),
};
const RESAVE: Spec = Spec {
    name: "resave",
    switches: &[],
    values: &[],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const DESCRIBE: Spec = Spec {
    name: "describe",
    switches: &["--dry-run"],
    values: &[
        "--pass",
        "--model",
        "--describe-config",
        "--timeout-seconds",
        "--confidence-threshold",
        "--project",
        "--platform",
        "--firmware",
        "--limit",
        "--branch",
        "--base",
        "--author-email",
        "--worktree",
        "--remote",
        "--functions-per-batch",
        "--max-refusals",
        "--escalate-with",
        "--max-tool-calls",
        "--escalation-max-refusals",
    ],
    repeated: &["--escalate-through"],
    exclusive: &[],
    positional: (1, 2),
};
const MCP: Spec = Spec {
    name: "mcp",
    switches: &["--rw"],
    values: &["--project", "--platform", "--firmware"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const FILL_READING_FINGERPRINTS: Spec = Spec {
    name: "fill-reading-fingerprints",
    switches: &["--dry-run"],
    values: &["--platform", "--library"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const NOTES: Spec = Spec {
    name: "notes",
    switches: &["--json"],
    values: &["--library"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const IDENTITY: Spec = Spec {
    name: "identity",
    switches: &[],
    values: &[
        "--measured",
        "--platform",
        "--library",
        "--image",
        "--class",
    ],
    repeated: &[],
    exclusive: &[
        ("--library", "--image"),
        ("--library", "--class"),
        ("--image", "--class"),
    ],
    positional: (0, 0),
};
const KERNEL: Spec = Spec {
    name: "kernel",
    switches: &[],
    values: &["--syscall", "--platform"],
    repeated: &[],
    exclusive: &[],
    positional: (0, 0),
};
const STORE: Spec = Spec {
    name: "store",
    switches: &[],
    values: &["--platform", "--firmware", "--id"],
    repeated: &[],
    exclusive: &[],
    positional: (1, 2),
};

/// Every subcommand's spec, in the usage's order.
const SPECS: &[&Spec] = &[
    &DESCRIBE,
    &MEASURE,
    &VALIDATE,
    &CHECK,
    &GENERATE,
    &MANUALS,
    &NAMES_REPORT,
    &LIBC_REPORT,
    &SITE,
    &EXTERNAL_PS4LIBDOC,
    &EXTERNAL_PS5RS,
    &EXTERNAL_FREEBSD_MAN,
    &INGEST_KLOG,
    &HINTS,
    &RESAVE,
    &STRUCTURE_IDS,
    &FILL_READING_FINGERPRINTS,
    &NOTES,
    &MCP,
    &IDENTITY,
    &KERNEL,
    &STORE,
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let code = run(
        &args,
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    std::process::exit(code)
}

/// Why, and the usage: the exit code of a usage error.
fn usage(io: &mut Io<'_>, why: &str) -> i32 {
    io.err(&format!("{why}\n{USAGE}"));
    USAGE_CODE
}

/// A command's own code, with the usage added after a usage error it found itself.
fn with_usage(io: &mut Io<'_>, code: i32) -> i32 {
    if code == USAGE_CODE {
        io.err(USAGE);
    }
    code
}

fn run(args: &[String], io: &mut Io<'_>) -> i32 {
    let Some((cmd, rest)) = args.split_first() else {
        return usage(io, "no subcommand");
    };
    let Some(spec) = SPECS.iter().find(|s| s.name == cmd) else {
        return usage(io, &format!("no subcommand {cmd}"));
    };
    let p = match parse(spec, rest) {
        Ok(p) => p,
        Err(u) => return usage(io, &u.0),
    };
    // The commands that read the pinned tools refuse, naming what is missing, when they are not
    // where `cargo xtask bootstrap` puts them.
    macro_rules! located {
        () => {
            match atlas_app::settings::Settings::located() {
                Ok(s) => s,
                Err(e) => {
                    io.err(&format!("FAILED  {e}"));
                    return 1;
                }
            }
        };
    }
    match spec.name {
        "describe" => {
            if let Err(why) = describe::validate(&p) {
                return usage(io, &why);
            }
            describe::run(&p, io)
        }
        "measure" => measure(&p, io),
        "validate" => {
            atlas_app::commands::measure::validate(&p.positional, p.has("--measured"), io)
        }
        "check" => {
            let s = located!();
            let code = atlas_app::commands::check::check(&check(&p), &s, io);
            with_usage(io, code)
        }
        "generate" => {
            let s = located!();
            atlas_app::commands::generate::generate(&generate(&p), &s, io)
        }
        "manuals" => {
            let s = located!();
            atlas_app::commands::generate::manuals(&generate(&p), &s, io)
        }
        "names-report" => {
            let s = located!();
            let list = match s.sce_symbols.read() {
                Ok(l) => l,
                Err(e) => {
                    io.err(&format!("FAILED  {e}"));
                    return 1;
                }
            };
            let r = atlas_app::commands::names_report::NamesReport {
                firmware: PathBuf::from(&p.positional[0]),
                root: path(&p, "--root").unwrap_or_else(|| PathBuf::from(".")),
            };
            atlas_app::commands::names_report::names_report(&r, &list, io)
        }
        "libc-report" => {
            let s = located!();
            atlas_app::commands::generate::libc_report(&generate(&p), &s, io)
        }
        "site" => {
            let s = located!();
            // ps4-abi decision-34: the home's and the store's paths are never published; where no store
            // is located, none is named.
            let locator = Locator::from_process();
            let store = atlas_app::commands::store::located(&locator).ok();
            let stores: Vec<&std::path::Path> = locator
                .home
                .iter()
                .map(PathBuf::as_path)
                .chain(store.iter().map(|s| s.root.as_path()))
                .collect();
            let code = atlas_app::commands::generate::site(&generate(&p), &s, &stores, io);
            with_usage(io, code)
        }
        "external-ps4libdoc" => {
            let repo = match p.positional.first() {
                Some(r) => PathBuf::from(r),
                None => match atlas_app::commands::Cache::from_env() {
                    Ok(c) => c.ps4libdoc(),
                    Err(e) => {
                        io.err(&format!("FAILED  {e}"));
                        return 1;
                    }
                },
            };
            let x = Ps4libdoc {
                repo,
                out: path(&p, "--out"),
                check: p.has("--check"),
            };
            atlas_app::commands::external::ps4libdoc(&x, io)
        }
        "external-ps5rs" => {
            let list = match atlas_app::settings::ps5rs_list() {
                Ok(l) => l,
                Err(e) => {
                    io.err(&format!("FAILED  {e}"));
                    return 1;
                }
            };
            let x = Ps5rs {
                list,
                out: path(&p, "--out"),
                measured: path(&p, "--measured"),
                external: path(&p, "--external"),
                check: p.has("--check"),
            };
            atlas_app::commands::external::ps5rs(&x, io)
        }
        "migrate-structure-ids" => {
            let files: Vec<_> = p.positional.iter().map(PathBuf::from).collect();
            atlas_app::commands::structure_ids::migrate(&files, io)
        }
        "resave" => {
            let s = located!();
            atlas_app::commands::resave::resave(&s, io)
        }
        "mcp" => {
            let Some(project) = path(&p, "--project") else {
                return usage(io, "mcp needs --project <dir>");
            };
            match open_project(
                &p,
                &project,
                &Locator::from_process(),
                atlas_app::settings::Settings::located(),
            ) {
                Ok(mut opened) => {
                    for finding in &opened.findings {
                        io.err(finding);
                    }
                    let result = if p.has("--rw") {
                        mcp::serve_rw(&mut opened.app, std::io::stdin().lock(), io.out)
                    } else {
                        mcp::serve(&opened.app, std::io::stdin().lock(), io.out)
                    };
                    match result {
                        Ok(()) => 0,
                        Err(e) => {
                            io.err(&format!("FAILED  {e}"));
                            1
                        }
                    }
                }
                Err(e) => {
                    io.err(&format!("REFUSED  {e}"));
                    1
                }
            }
        }
        "fill-reading-fingerprints" => {
            let asked = atlas_app::commands::reading_fingerprints::Fill {
                platform: owned(&p, "--platform"),
                library: owned(&p, "--library"),
                dry_run: p.has("--dry-run"),
            };
            let code = atlas_app::commands::reading_fingerprints::in_project(
                &asked,
                &Locator::from_process(),
                atlas_app::settings::Settings::located(),
                io,
            );
            with_usage(io, code)
        }
        "notes" => {
            let n = atlas_app::commands::notes::Notes {
                library: owned(&p, "--library"),
                json: p.has("--json"),
            };
            let settings = atlas_app::settings::Settings::located();
            atlas_app::commands::notes::notes(&n, &Locator::from_process(), settings, io)
        }
        "external-freebsd-man" => {
            let s = located!();
            let f = FreebsdMan {
                out: path(&p, "--out"),
                names: path(&p, "--names"),
                measured: path(&p, "--measured"),
                external: path(&p, "--external"),
                check: p.has("--check"),
            };
            atlas_app::commands::external::freebsd_man(&f, &s, io)
        }
        "ingest-klog" => {
            let k = IngestKlog {
                hardware: p.positional.first().map(PathBuf::from),
                out: path(&p, "--out"),
                external: path(&p, "--external"),
                raw: path(&p, "--raw"),
                cut_from: path(&p, "--cut-from"),
                check: p.has("--check"),
            };
            atlas_app::commands::klog::ingest_klog(&k, io)
        }
        "hints" => {
            let Some(library) = owned(&p, "--library") else {
                return usage(io, "hints needs --library");
            };
            let callers: Vec<PathBuf> = p.all("--callers").iter().map(PathBuf::from).collect();
            if callers.is_empty() {
                return usage(io, "hints needs --callers <dir>");
            }
            let h = Hints {
                library,
                callers,
                measured: path(&p, "--measured"),
                external: path(&p, "--external"),
                out: path(&p, "--out"),
            };
            let home = Locator::from_process().home;
            atlas_app::commands::hints::hints(&h, home.as_deref(), io)
        }
        "kernel" => {
            let nr = match owned(&p, "--syscall").and_then(|s| s.parse::<u64>().ok()) {
                Some(n) => n,
                None => return usage(io, "--syscall requires a nonnegative decimal number"),
            };
            atlas_app::commands::kernel::kernel(
                nr,
                owned(&p, "--platform").as_deref(),
                &Locator::from_process(),
                io,
            )
        }
        "identity" => {
            let class = match owned(&p, "--class").map(|c| c.parse::<u64>()) {
                None => None,
                Some(Ok(c)) => Some(c),
                Some(Err(_)) => return usage(io, "--class takes a class's id, a number"),
            };
            let l = atlas_app::commands::identity::Listing {
                measured: path(&p, "--measured"),
                platform: owned(&p, "--platform"),
                library: owned(&p, "--library"),
                image: owned(&p, "--image"),
                class,
            };
            atlas_app::commands::identity::identity(&l, io)
        }
        "store" => match store(&p) {
            Ok(command) => {
                atlas_app::commands::store::store(&command, &Locator::from_process(), io)
            }
            Err(why) => usage(io, &why),
        },
        other => usage(io, &format!("no subcommand {other}")),
    }
}

fn path(p: &Parsed, flag: &str) -> Option<PathBuf> {
    p.value(flag).map(PathBuf::from)
}

/// MCP and both describe passes use the application's session selection and validation.
fn open_project(
    p: &Parsed,
    root: &std::path::Path,
    locator: &Locator,
    settings: Result<atlas_app::settings::Settings, atlas_app::settings::Unlocated>,
) -> Result<atlas_app::commands::project::Opened, String> {
    atlas_app::commands::project::open_read_only_on(
        root,
        p.value("--platform"),
        p.value("--firmware"),
        locator,
        settings,
    )
}

fn owned(p: &Parsed, flag: &str) -> Option<String> {
    p.value(flag).map(str::to_string)
}

/// The sweep's cache, unless `--no-cache`.
fn sweep_cache(p: &Parsed) -> Option<PathBuf> {
    (!p.has("--no-cache")).then(|| {
        atlas_app::commands::measure::sweep_cache(
            std::env::var_os("ORBATLAS_SWEEP_CACHE").map(PathBuf::from),
            Locator::from_process().home.as_deref(),
        )
    })
}

/// `measure --library` or `--all` in the project that is the working directory.
fn measure_in_project(p: &Parsed, io: &mut Io<'_>) -> i32 {
    let given: Vec<&str> = PER_IMAGE
        .iter()
        .copied()
        .chain(["--other-image", "--system-image"])
        .filter(|f| p.value(f).is_some() || !p.all(f).is_empty())
        .collect();
    if !given.is_empty() {
        return usage(
            io,
            &format!(
                "measure without --image finds the inputs in the project: {} is for --image",
                given.join(", ")
            ),
        );
    }
    let root = match std::env::current_dir() {
        Ok(d) => d,
        Err(e) => {
            io.err(&format!("Error: the working directory: {e}"));
            return 1;
        }
    };
    let cache = match atlas_app::commands::Cache::from_env() {
        Ok(c) => c,
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    };
    let m = InProject {
        root,
        library: owned(p, "--library"),
        platform: owned(p, "--platform"),
        firmware: owned(p, "--firmware"),
        out: path(p, "--out"),
        stdout: p.has("--stdout"),
        kind: owned(p, "--kind"),
        check: p.has("--check"),
        sweep_cache: sweep_cache(p),
    };
    let code = atlas_app::commands::in_project::in_project(&m, &Locator::from_process(), cache, io);
    with_usage(io, code)
}

fn measure(p: &Parsed, io: &mut Io<'_>) -> i32 {
    if p.value("--image").is_none() && (p.has("--all") || p.value("--library").is_some()) {
        return measure_in_project(p, io);
    }
    if p.has("--check") {
        return usage(
            io,
            "measure --check is for --library or --all, in a project",
        );
    }
    let (Some(image), Some(library)) = (p.value("--image"), p.value("--library")) else {
        return usage(
            io,
            "measure needs --image and --library, or in a project --library or --all",
        );
    };
    let budget = match p.value("--budget").map(parse_number).transpose() {
        Ok(b) => b,
        Err(e) => return usage(io, &e),
    };
    let m = Measure {
        image: PathBuf::from(image),
        library: library.to_string(),
        platform: owned(p, "--platform"),
        module: owned(p, "--module"),
        firmware: owned(p, "--firmware"),
        source_path: owned(p, "--source-path"),
        import_return: owned(p, "--import-return"),
        budget,
        kernel_arity_from: path(p, "--kernel-arity-from"),
        kernel_arity_commit: owned(p, "--kernel-arity-commit"),
        callers: path(p, "--callers"),
        callers_name: owned(p, "--callers-name"),
        other_images: p.all("--other-image").iter().map(PathBuf::from).collect(),
        system_images: p.all("--system-image").iter().map(PathBuf::from).collect(),
        sweep_cache: sweep_cache(p),
        out: path(p, "--out"),
        stdout: p.has("--stdout"),
    };
    let code = atlas_app::commands::measure::measure(&m, io);
    with_usage(io, code)
}

/// A number in decimal or with `0x`.
fn parse_number(s: &str) -> Result<u64, String> {
    let parsed = match s.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => s.parse(),
    };
    parsed.map_err(|e| format!("{s}: {e}"))
}

fn check(p: &Parsed) -> Check {
    Check {
        positional: p.positional.clone(),
        hardware: owned(p, "--hardware"),
        corpora: p.all("--corpus").to_vec(),
        no_corpora: p.has("--no-corpora"),
        no_hardware: p.has("--no-hardware"),
        older: p.all("--older").to_vec(),
        // ATL-84: the store a corpus source is held to, as `store` locates it.
        store: path(p, "--store").or_else(|| {
            (!p.has("--no-store"))
                .then(|| atlas_app::commands::store::located(&Locator::from_process()).ok())
                .flatten()
                .map(|s| s.root)
        }),
        no_store: p.has("--no-store"),
    }
}

fn generate(p: &Parsed) -> Generate {
    Generate {
        out: path(p, "--out"),
        measured: path(p, "--measured"),
        names: path(p, "--names"),
        external: path(p, "--external"),
        freebsd_man: path(p, "--freebsd-man"),
        include: path(p, "--include"),
        libraries: p.all("--library").to_vec(),
        check: p.has("--check"),
    }
}

/// `store <sub> [<path>]` with the flags its subcommand takes, or why not.
fn store(p: &Parsed) -> Result<StoreCommand, String> {
    let sub = p.positional[0].as_str();
    let arg = p.positional.get(1).map(PathBuf::from);
    let takes = |flags: &[&str], arg_needed: bool| -> Result<(), String> {
        for f in STORE.values {
            if p.value(f).is_some() && !flags.contains(f) {
                return Err(format!("store {sub} takes no {f}"));
            }
        }
        match (arg_needed, &arg) {
            (true, None) => Err(format!("store {sub} needs a path")),
            (false, Some(a)) => Err(format!("store {sub} takes no {:?}", a.display())),
            _ => Ok(()),
        }
    };
    let path = || arg.clone().unwrap_or_default();
    Ok(match sub {
        "init" => {
            takes(&[], true)?;
            StoreCommand::Init(path())
        }
        "add-firmware" => {
            takes(&["--platform", "--firmware"], true)?;
            let (Some(platform), Some(firmware)) = (p.value("--platform"), p.value("--firmware"))
            else {
                return Err("store add-firmware needs --platform and --firmware".into());
            };
            StoreCommand::AddFirmware {
                dump: path(),
                platform: platform.into(),
                firmware: firmware.into(),
            }
        }
        "add-callers" => {
            takes(&["--platform", "--id"], true)?;
            StoreCommand::AddCallers {
                dir: path(),
                id: owned(p, "--id"),
                platform: owned(p, "--platform"),
            }
        }
        "add-hardware" => {
            takes(&[], true)?;
            StoreCommand::AddHardware(path())
        }
        "list" => {
            takes(&[], false)?;
            StoreCommand::List
        }
        "verify" => {
            takes(&[], false)?;
            StoreCommand::Verify
        }
        "path" => {
            takes(&[], false)?;
            StoreCommand::Path
        }
        _ => return Err(format!("no store subcommand {sub}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every subcommand and every flag a spec accepts is in the usage, so the usage cannot drift
    /// from what is read. The control: a flag no spec takes is in no usage line.
    #[test]
    fn every_specs_flags_are_in_the_usage() {
        for spec in SPECS {
            assert!(
                USAGE.contains(&format!("atlas-cli {} ", spec.name)),
                "{}",
                spec.name
            );
            for flag in spec.flags() {
                assert!(USAGE.contains(flag), "{} {flag}", spec.name);
            }
        }
        assert!(!USAGE.contains("--no-such-flag"));
        assert!(!SPECS.iter().any(|s| s.flags().contains("--no-such-flag")));
    }
}
