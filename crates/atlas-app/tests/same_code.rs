// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-100.7 (decision-31 points 3 and 7): a function shown as the same code as a known one, over
//! a project of atlas_app::tiny of this test's own with tiny.c's code copied into another image
//! (libSceTinyCopy, which exports two of tiny's unexported functions and the device's) and with
//! PS5 measured beside PS4. What the summary and a call's card say is read from the identity kind
//! measured/ holds; the code on the other platform from both images; nothing names the function.
//! Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, CallAt, FunctionId, OtherIs, SameLevel, SameTarget};
use atlas_app::tiny;
use atlas_shared::nid;

/// The project, built in a directory of this test's own, with the copy and PS5's module.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-same-code-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let copy_flags = tiny::copy_flags();
    let copy_flags: Vec<&str> = copy_flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: Some(sce(support::sce_module::build_copy_as(
            &out.join("copy"),
            &copy_flags,
            &tiny::TINY_COPY_EXPORTS,
            tiny::TINY_COPY,
        ))),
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
    dir
}

fn unexported(at: u64) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: format!("fn_{at:x}"),
    }
}

fn export(library: &str, name: &str) -> FunctionId {
    FunctionId {
        library: library.into(),
        function: nid(name),
    }
}

#[test]
fn a_function_is_shown_the_same_code_as_a_known_one_and_never_named_by_it() {
    let dir = project();
    let copy = format!("{}.sprx", tiny::TINY_COPY);
    {
        let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        let at = app.revision();
        let same = |f: &FunctionId| app.summary(at, f).unwrap_or_else(|r| panic!("{r}")).same;

        // fn_600 is the copy's sceTinyErrnoCallee, identical: nothing differs.
        let (start, name) = tiny::TINY_COPY_ERRNO_CALLEE;
        let s = same(&unexported(start)).expect("fn_600's match");
        assert_eq!(1, s.same.len(), "{s:#?}");
        let m = &s.same[0];
        assert_eq!(Some(name), m.name.as_deref());
        assert_eq!(vec![nid(name)], m.nids);
        assert_eq!(
            (None, copy.as_str()),
            (m.library.as_deref(), m.image.as_str())
        );
        assert_eq!(SameLevel::Identical, m.level);
        assert!(m.differs.is_empty());
        assert_eq!(None, m.opens, "no library is measured from the copy");
        assert_eq!(1, s.nid_sets);

        // fn_ba0 is its sceTinyDeviceInit but for the globals it writes, each listed as data.
        let (start, name) = tiny::TINY_COPY_DEVICE_INIT;
        let s = same(&unexported(start)).expect("fn_ba0's match");
        let m = &s.same[0];
        assert_eq!(Some(name), m.name.as_deref());
        assert_eq!(SameLevel::SameReferences, m.level);
        assert!(!m.differs.is_empty());
        for d in &m.differs {
            assert!(
                matches!(
                    (&d.here, &d.there),
                    (SameTarget::Data { .. }, SameTarget::Data { .. })
                ),
                "{d:?}"
            );
        }

        // sceTinyDeviceSize, an export, is the copy's: the same instructions, since the function
        // it hands pthread_once is exported there and not here.
        let s = same(&export(tiny::TINY, tiny::TINY_DEVICE)).expect("its match");
        let m = &s.same[0];
        assert_eq!(Some(tiny::TINY_DEVICE), m.name.as_deref());
        assert_eq!(SameLevel::SameInstructions, m.level);
        assert!(
            m.differs.iter().any(|d| matches!(
                (&d.here, &d.there),
                (SameTarget::Function { address }, SameTarget::Export { name: Some(n), .. })
                    if *address == start && n == name
            )),
            "{m:#?}"
        );

        // libSceTinyCaller's export is libSceTinyOuter's, which imports from another library: the
        // same instructions, its match opening Outer's code.
        let one = export(tiny::TINY_CALLER, tiny::SET_CALLER);
        let s = same(&one).expect("the caller's match");
        let m = &s.same[0];
        assert_eq!(Some(tiny::TINY_OUTER), m.library.as_deref());
        assert_eq!(SameLevel::SameInstructions, m.level);
        assert_eq!(Some(export(tiny::TINY_OUTER, tiny::SET_CALLER)), m.opens);
        assert!(m.differs.iter().any(|d| matches!(
            (&d.here, &d.there),
            (SameTarget::Import { library: Some(a), .. }, SameTarget::Import { library: Some(b), .. })
                if a == tiny::TINY && b == tiny::TINY_UNMEASURED
        )));

        // The controls: a function of tiny whose twin in the copy nothing exports, and an
        // export no other image exports the code of, are shown none.
        assert_eq!(None, same(&unexported(0xd10)));
        assert_eq!(None, same(&export(tiny::TINY, tiny::TINY_FUNCTION)));

        // A call's card says it of its callee: sceTinyMergedValues calls fn_600.
        let merged = export(tiny::TINY, tiny::TINY_MERGED);
        let c = app
            .function_c(at, &merged)
            .unwrap_or_else(|r| panic!("{r}"));
        let call = |target: &FunctionId| {
            c.lines.iter().enumerate().find_map(|(line, l)| {
                l.calls
                    .iter()
                    .position(|k| k.target.as_ref() == Some(target))
                    .map(|call| CallAt {
                        function: merged.clone(),
                        line,
                        call,
                    })
            })
        };
        let callee = unexported(tiny::TINY_COPY_ERRNO_CALLEE.0);
        let card = app
            .call_card(at, &call(&callee).expect("the call of fn_600"))
            .unwrap_or_else(|r| panic!("{r}"));
        assert_eq!(callee, card.callee);
        assert_eq!(
            Some(tiny::TINY_COPY_ERRNO_CALLEE.1),
            card.same.as_ref().and_then(|s| s.same[0].name.as_deref())
        );

        // decision-31 point 3: the match names nothing. Its Name dialog proposes no name of the
        // copy's (the control: the match is there, above).
        let init = app
            .internal(at, &unexported(tiny::TINY_COPY_DEVICE_INIT.0))
            .unwrap_or_else(|r| panic!("{r}"));
        assert_eq!(None, init.name);
        for n in &init.names {
            assert!(
                !tiny::TINY_COPY_EXPORTS.contains(&n.name.as_str()),
                "{} proposed from the match",
                n.name
            );
        }
    }

    // decision-31 point 7: the code on PS5, in the take across platforms, read from both
    // platforms' images: tiny.c's code the same, the globals not shown the same.
    {
        let both = tiny::both(&dir).unwrap_or_else(|e| panic!("{e}"));
        let app = tiny::open_both(&both, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        let at = app.revision();
        let sides = |f: &FunctionId| app.other_sides(at, f).unwrap_or_else(|r| panic!("{r}"));
        let ps5 = |name: &str| {
            sides(&export(tiny::TINY, name))
                .into_iter()
                .find(|s| s.platform == "ps5")
                .expect("PS5's side")
        };
        // sceTinyStateSet: the same code but for the global it writes, data on each.
        let set = ps5(tiny::TAKE_FROM_PS5);
        assert_eq!(OtherIs::Same, set.is);
        let code = set.code.expect("its code there");
        assert_eq!(Some(SameLevel::SameReferences), code.level, "{code:#?}");
        assert!(!code.differs.is_empty());
        assert!(code.differs.iter().all(|d| matches!(
            (&d.here, &d.there),
            (SameTarget::Data { .. }, SameTarget::Data { .. })
        )));
        // sceTinyTakesMode: measured otherwise there (its floor written by the test), and its
        // code identical: the reading is the code's, beside the facts, not of them.
        let mode = ps5(tiny::TAKE_REFUSED);
        assert_eq!(OtherIs::Differs, mode.is);
        let code = mode.code.expect("its code there");
        assert_eq!(Some(SameLevel::Identical), code.level);
        assert!(code.differs.is_empty());
        // The controls: the errno-wrapper, written in assembly with no extent of `.eh_frame`, has
        // no body to compare; a function PS4 does not export is compared with nothing.
        assert_eq!(None, ps5(tiny::TINY_ERRNO).code);
        let only = sides(&export(tiny::TINY, tiny::ONLY_ON_PS5));
        assert!(only.iter().all(|s| s.code.is_none()), "{only:#?}");
        // Nothing of it is written: measured/ holds no file of PS5's identity.
        assert!(!both.join(tiny::REPO).join("measured/ps5/identity").exists());
    }

    // The control: measured/ without the identity kind shows no match.
    std::fs::remove_dir_all(dir.join(tiny::REPO).join("measured/ps4/identity")).expect("rm");
    let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let s = app
        .summary(app.revision(), &unexported(tiny::TINY_COPY_ERRNO_CALLEE.0))
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(None, s.same);
    std::fs::remove_dir_all(&dir).ok();
}
