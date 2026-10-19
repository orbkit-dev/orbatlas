// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-48: an address the C prints as a number is the global there, over a project of
//! atlas_app::tiny of this test's own. tiny.c's sceTinyDeviceSize passes tiny_device_once (bss) to
//! pthread_once, which decomp prints `pthread_once((int4 *)0x…,fn_…)`: the constant's subject is
//! the global, from the instruction that takes its address, so its menu offers Name it and the
//! name its use proposes, `<the init function>_once`; taken, decomp is told the symbol and prints
//! `&<name>`. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Action, Atlas, Command, FunctionC, FunctionId, Subject, TokenAt, TokenKind};
use atlas_app::tiny;

fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-addresses-{}", std::process::id()));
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

fn c(app: &atlas_app::api::App, f: &FunctionId) -> FunctionC {
    app.function_c(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn text(c: &FunctionC, line: usize) -> String {
    c.lines[line]
        .tokens
        .iter()
        .map(|t| t.text.as_str())
        .collect()
}

#[test]
fn an_address_printed_as_a_number_is_the_global_there() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let size = FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_DEVICE),
    };
    let sc = c(&app, &size);
    let line = (0..sc.lines.len())
        .find(|&i| text(&sc, i).contains("pthread_once("))
        .expect("the pthread_once line");
    let l = &sc.lines[line];
    let init = l
        .calls
        .iter()
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("tiny_device_init passed");
    // The constant is the global at the address it prints.
    let (token, t) = l
        .tokens
        .iter()
        .enumerate()
        .find(|(_, t)| t.kind == TokenKind::Constant && t.text.starts_with("0x"))
        .unwrap_or_else(|| panic!("no constant on {}", text(&sc, line)));
    let address = u64::from_str_radix(&t.text[2..], 16).expect("hex");
    assert_eq!(
        Some(Subject::Global { address }),
        t.subject,
        "{}",
        text(&sc, line)
    );
    let at = TokenAt {
        function: size.clone(),
        line,
        token,
    };
    let menu = app
        .token_menu(app.revision(), &at)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        menu.items.iter().any(|i| i.action == Action::Global),
        "{menu:?}"
    );
    let once = format!("{}_once", init.function);
    let take = menu
        .items
        .iter()
        .find(|i| i.action == Action::Take && i.label == format!("Take {once}"))
        .unwrap_or_else(|| panic!("no Take {once}: {menu:?}"));
    assert!(
        take.detail
            .contains("passed to pthread_once as its argument 1")
            && take.detail.contains("the once control of"),
        "{}",
        take.detail
    );
    let p = app
        .global_proposal(app.revision(), &at)
        .unwrap_or_else(|r| panic!("{r}"));
    let n = p
        .names
        .iter()
        .find(|n| n.name == once)
        .expect("proposed in the dialog");
    assert_eq!(take.edit.as_ref(), Some(&n.edit));
    // pthread_once's prototype is Ghidra's guess here: no type is proposed from it, nor its
    // parameter's name.
    assert_eq!(1, p.names.len(), "{:?}", p.names);

    // The controls: the constants of the init's C (a size, a mode, an ioctl's command) take no
    // address of the image's data, and stay constants.
    let ic = c(&app, &init);
    let constants: Vec<_> = ic
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.kind == TokenKind::Constant)
        .collect();
    assert!(!constants.is_empty());
    assert!(
        constants.iter().all(|t| t.subject.is_none()),
        "{constants:?}"
    );

    // Taken: decomp is told the symbol, and prints its address by its name.
    let against = app.revision();
    app.command(Command {
        against,
        edit: n.edit.clone(),
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let named = c(&app, &size);
    let line = (0..named.lines.len())
        .find(|&i| text(&named, i).contains("pthread_once("))
        .expect("the pthread_once line");
    println!("{}", text(&named, line));
    assert!(
        text(&named, line).contains(&format!("&{once}")),
        "{}",
        text(&named, line)
    );
    assert!(
        named.lines[line]
            .tokens
            .iter()
            .any(|t| t.text == once && t.subject == Some(Subject::Global { address })),
        "{:?}",
        named.lines[line]
    );
    std::fs::remove_dir_all(&dir).ok();
}
