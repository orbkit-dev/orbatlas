// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-Licfn a_function_no_call_sitfn a_global_lists_fn find_searches_the_c_of_every_function_of_the_library(app: &mut App) {very_function_that_reads_or_writes_it(app: &App) {_calls_directly_says_so(app: &App) {nse-Identifier: BSD-2-Clause

//! ATL-59.10–59.12: the code's cross-references, over a project of atlas_app::tiny of this test's
//! own. tiny_device_init (fn_<addr>) is passed by sceTinyDeviceSize to pthread_once and called
//! by nothing, and writes six globals; another unexported function is called; ATL-103, it is
//! found by an address it holds. Every check with its control.

mod support;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use atlas_api::{
    Atlas, DirectCalls, FindAsk, FunctionId, Job, JobState, Refusal, StartJob, Subject, TouchKind,
};
use atlas_app::api::App;
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-xref-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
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
    dir
}

fn size() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_DEVICE),
    }
}

/// tiny_device_init: the function sceTinyDeviceSize passes by its address.
fn init(app: &App) -> FunctionId {
    let c = app
        .function_c(app.revision(), &size())
        .unwrap_or_else(|r| panic!("{r}"));
    c.lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("the init passed")
}

/// ATL-59.11: tiny_device_init is called by no call site of its image, only passed by its
/// address; the control, an unexported function the C calls, is called directly.
fn a_function_no_call_site_calls_directly_says_so(app: &App) {
    let at = app.revision();
    let init = init(app);
    let card = app.summary(at, &init).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(Some(DirectCalls::NotCalled { passed: 1 }), card.direct);
    // The control: an unexported function some function of the image calls.
    let called = app
        .functions()
        .into_iter()
        .filter_map(|(f, _)| app.function_c(at, &f).ok())
        .flat_map(|c| c.lines.into_iter().flat_map(|l| l.calls))
        .filter(|k| !k.passed)
        .filter_map(|k| k.target)
        .find(|f| f.function.starts_with("fn_") && f.library == tiny::TINY)
        .expect("an unexported function called");
    let card = app.summary(at, &called).unwrap_or_else(|r| panic!("{r}"));
    assert!(
        matches!(card.direct, Some(DirectCalls::Called { sites }) if sites >= 1),
        "{:?}",
        card.direct
    );
}

/// ATL-59.10: a global tiny_device_init writes lists it, with the write, as the same accesses
/// Module state's range lists; the control, an address no access touches, lists none.
fn a_global_lists_every_function_that_reads_or_writes_it(app: &App) {
    let at = app.revision();
    let init = init(app);
    let ic = app.function_c(at, &init).unwrap_or_else(|r| panic!("{r}"));
    let globals: Vec<u64> = ic
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .collect();
    assert!(
        !globals.is_empty(),
        "no global in the C of {}",
        init.function
    );
    let mut written = 0;
    for &address in &globals {
        let t = app
            .touches(at, tiny::TINY, address)
            .unwrap_or_else(|r| panic!("{r}"));
        assert!(t.start <= address && address < t.end, "{t:?}");
        let own = t.functions.iter().find(|f| f.function == init);
        let Some(own) = own else { continue };
        if own.touches.iter().any(|x| x.kind == TouchKind::Write) {
            written += 1;
        }
        for f in &t.functions {
            for x in &f.touches {
                assert!(
                    !matches!(x.kind, TouchKind::Unclassified { .. }),
                    "{x:?}: measured/ names every access tiny's code makes"
                );
                // Each access is one Module state's range of the same bytes lists.
                let d = app
                    .range_detail(at, tiny::TINY, t.start, t.end)
                    .unwrap_or_else(|r| panic!("{r}"));
                assert!(d.accesses.iter().any(|a| a.at == x.at), "{x:?} {d:?}");
            }
        }
    }
    assert!(written >= 1, "tiny_device_init writes its globals");
    // The control: an address of the image no access touches.
    let none = app
        .touches(at, tiny::TINY, 0x1)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(none.functions.is_empty(), "{none:?}");
}

/// A job run to its end: its id and how it ended.
fn run(app: &mut App, job: Job) -> (atlas_api::JobId, JobState) {
    let against = app.revision();
    let started = app
        .start_job(StartJob { against, job })
        .unwrap_or_else(|r| panic!("{r}"));
    let since = Instant::now();
    loop {
        let p = started.watch.progress();
        if p.state.ended() {
            return (started.id, p.state);
        }
        assert!(since.elapsed() < Duration::from_secs(600), "still running");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// How many functions' C a finished Find kept, from its message ("…; the C of N more
/// function(s) kept").
fn kept(message: &str) -> usize {
    message
        .rsplit("the C of ")
        .next()
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no count kept in {message:?}"))
}

/// ATL-59.12: Find over the whole library searches the C of every function, as the code view's
/// Find matches a token, and keeps the matches for the revision it ran at; nothing of the project
/// changes. The C it read is kept: a second search reads none. Controls: before it is finished,
/// and after one is cancelled, nothing is found; a text no C holds finds nothing; nothing typed is
/// refused naming its field.
fn find_searches_the_c_of_every_function_of_the_library(app: &mut App) {
    let at = app.revision();
    let init = init(app);
    let ic = app.function_c(at, &init).unwrap_or_else(|r| panic!("{r}"));
    let text = ic
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(t.subject, Some(Subject::Global { .. })))
        .map(|t| t.text.trim().to_string())
        .expect("a global's name");
    let ask = FindAsk {
        library: tiny::TINY.into(),
        text: text.clone(),
    };
    let job = Job::Find {
        library: ask.library.clone(),
        text: ask.text.clone(),
    };
    let (id, state) = run(app, job.clone());
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    // The control: not finished, nothing is found yet.
    assert!(matches!(
        app.library_find(at, &ask),
        Err(Refusal::NotFound { .. })
    ));
    let applied = app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(at, applied.revision, "a find changes nothing");
    let found = app.library_find(at, &ask).unwrap_or_else(|r| panic!("{r}"));
    let own = found
        .functions
        .iter()
        .find(|f| f.function == init)
        .unwrap_or_else(|| panic!("{} not found in {found:?}", init.function));
    // Every match is a token of the C the code view shows that Find finds.
    for l in &own.lines {
        for &k in &l.tokens {
            assert!(atlas_api::finds(&text, &ic.lines[l.line].tokens[k].text));
        }
    }
    assert_eq!(own.lines, atlas_api::LibraryFound::lines_of(&ic, &text));
    assert!(found.searched > found.functions.len());
    // The C the session had read (sceTinyDeviceSize's, tiny_device_init's) was not read again.
    let first = kept(&applied.message);
    assert!(first + 2 <= found.searched, "{} {found:?}", applied.message);
    assert!(first > 0);
    // The C it read was kept: the same search again reads none.
    let again = Job::Find {
        library: ask.library.clone(),
        text: "no_such_name_anywhere".into(),
    };
    let (id, _) = run(app, again);
    let applied = app.finish_job(id).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(0, kept(&applied.message), "{}", applied.message);
    let none = app
        .library_find(
            at,
            &FindAsk {
                library: ask.library.clone(),
                text: "no_such_name_anywhere".into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(none.functions.is_empty(), "{none:?}");
    // The first search's matches are kept beside it.
    assert!(app.library_find(at, &ask).is_ok());

    // Controls: nothing typed is refused, naming its field; one cancelled keeps nothing.
    let refused = app.start_job(StartJob {
        against: at,
        job: Job::Find {
            library: tiny::TINY.into(),
            text: "  ".into(),
        },
    });
    assert!(
        matches!(&refused, Err(Refusal::Refused { field: Some(f), .. }) if f == "text"),
        "{refused:?}"
    );
    let other = FindAsk {
        library: tiny::TINY.into(),
        text: "return".into(),
    };
    let started = app
        .start_job(StartJob {
            against: at,
            job: Job::Find {
                library: other.library.clone(),
                text: other.text.clone(),
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    started.watch.cancel();
    while !started.watch.progress().state.ended() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(JobState::Cancelled, started.watch.progress().state);
    assert!(app.finish_job(started.id).is_err());
    assert!(app.library_find(at, &other).is_err());
    // A search that ended before its cancel, its result not yet taken, keeps nothing either (it
    // raced the cancel above on a fast machine). The control: its state was Succeeded.
    let ended = app
        .start_job(StartJob {
            against: at,
            job: Job::Find {
                library: other.library.clone(),
                text: other.text.clone(),
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    while !ended.watch.progress().state.ended() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        matches!(ended.watch.progress().state, JobState::Succeeded { .. }),
        "{:?}",
        ended.watch.progress().state
    );
    ended.watch.cancel();
    assert_eq!(JobState::Cancelled, ended.watch.progress().state);
    assert!(app.finish_job(ended.id).is_err());
    assert!(app.library_find(at, &other).is_err());
}

/// What names/, annotations/ and measured/ of the project hold, file by file.
fn data_files(dir: &std::path::Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &std::path::Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(at) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    for d in ["names", "annotations", "measured"] {
        walk(&dir.join(tiny::REPO).join(d), &mut out);
    }
    out.sort();
    out
}

/// ATL-103: tiny_device_init, which no call site of its image calls, is found by its start and
/// by an address inside it, as `fn_<start>`, the function a call to it is followed to, its C read
/// from it; an export's start finds the export by its NID. Nothing is written and the revision
/// stays. The control: an address in no function of the image is refused, saying so.
fn a_function_is_found_by_any_address_it_holds(app: &App, dir: &std::path::Path) {
    let at = app.revision();
    let before = data_files(dir);
    let init = init(app);
    let start = u64::from_str_radix(init.function.strip_prefix("fn_").expect("fn_"), 16)
        .expect("an address");
    for address in [start, start + 1] {
        let found = app
            .function_at(at, tiny::TINY, address)
            .unwrap_or_else(|r| panic!("{address:#x}: {r}"));
        assert_eq!(init, found.function, "{address:#x}");
        assert_eq!(
            (start, init.function.clone()),
            (found.start, found.name.clone())
        );
        assert!(found.end > address, "{found:?}");
        app.function_c(at, &found.function)
            .unwrap_or_else(|r| panic!("the C of {}: {r}", found.function.function));
    }
    let export = app
        .function_c(at, &size())
        .expect("sceTinyDeviceSize's C")
        .address;
    let found = app
        .function_at(at, tiny::TINY, export)
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        (size(), tiny::TINY_DEVICE),
        (found.function, found.name.as_str())
    );
    // The control: an address past every function of the image.
    let none = app.function_at(at, tiny::TINY, 0x10_0000);
    assert!(
        matches!(&none, Err(Refusal::Refused { why, .. }) if why.contains("no function")),
        "{none:?}"
    );
    assert_eq!(at, app.revision());
    assert!(before == data_files(dir), "opening by address wrote a file");
    assert!(!before.is_empty(), "no data file read");
}

/// One project for the three: tiny's cross-references.
#[test]
fn the_code_s_cross_references() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    a_function_no_call_site_calls_directly_says_so(&app);
    a_global_lists_every_function_that_reads_or_writes_it(&app);
    find_searches_the_c_of_every_function_of_the_library(&mut app);
    a_function_is_found_by_any_address_it_holds(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
}
