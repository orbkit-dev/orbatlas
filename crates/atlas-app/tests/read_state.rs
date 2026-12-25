// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-107.54: a function's C and its reading keys, asked through the API, do not depend on which
//! functions were read before. The control: decomp behind a filter that drops the commands the
//! fix rests on.

mod support;

use std::os::unix::fs::PermissionsExt;

use atlas_api::{Atlas, Command, CustomizeLocal, Edit, FunctionId, LocalId, Source, Storage};
use atlas_app::{settings::Settings, tiny};

const FIRST: &str = "sceReadStateFirst";
const SINK: &str = "sceReadStateSink";
const SHIFT: &str = "sceReadStateShift";

fn project() -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    // First merges two calls' XMM0 and passes it on in XMM0, which no annotation is keyed by. Sink
    // passes it on to Shift, which shifts it: what decomp takes Sink's parameter for depends on
    // whether it knows Shift's. First's slot is at entry RSP - 40.
    let header = dir.join("read-state.h");
    std::fs::write(
        &header,
        r#"
__asm__(".text\n"
".globl sceReadStateFirst\n.type sceReadStateFirst,@function\n"
"sceReadStateFirst:\n"
"push %rbx\nsub $32,%rsp\nmov %rdi,%rbx\n"
"test %esi,%esi\njz 1f\ncall *(%rbx)\njmp 2f\n"
"1: call *8(%rbx)\n2: mov $1,%eax\nlea (%rsp),%rdi\n"
"call sceReadStateSink\nadd $32,%rsp\npop %rbx\nret\n"
".size sceReadStateFirst,.-sceReadStateFirst\n"
".globl sceReadStateSink\n.type sceReadStateSink,@function\n"
"sceReadStateSink:\nsub $8,%rsp\nmovsd %xmm0,8(%rdi)\n"
"call sceReadStateShift\nadd $8,%rsp\nret\n"
".size sceReadStateSink,.-sceReadStateSink\n"
".globl sceReadStateShift\n.type sceReadStateShift,@function\n"
"sceReadStateShift:\nmovq %xmm0,%rax\nshr $3,%rax\nmov %rax,(%rdi)\nret\n"
".size sceReadStateShift,.-sceReadStateShift\n");
"#,
    )
    .unwrap();
    let out = dir.join("build");
    let (mut flags, mut also) = tiny::flags();
    flags.extend(["-include".into(), header.to_string_lossy().into_owned()]);
    also.extend([FIRST, SINK, SHIFT]);
    let flags: Vec<_> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
        tiny: support::sce_module::build_exporting(&out, &flags, &also).unwrap(),
        caller: support::sce_module::build_caller(&out).unwrap(),
        unmeasured: support::sce_module::build_exporting_as(
            &apart,
            &[],
            &[],
            tiny::TINY_UNMEASURED,
        )
        .unwrap(),
        outer: support::sce_module::build_caller_as(
            &apart,
            tiny::TINY_OUTER,
            tiny::TINY_UNMEASURED,
        )
        .unwrap(),
    };
    tiny::build(&dir, &modules, &support::settings()).unwrap();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = function(FIRST);
    let listing = app.listing(app.revision(), &function).unwrap();
    let at = listing.lines.iter().find_map(|l| l.address).unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Local(CustomizeLocal {
            local: LocalId {
                function,
                storage: Storage::Stack {
                    offset: "-0x28".into(),
                },
            },
            name: "slot".into(),
            ty: "uint64_t".into(),
            array: None,
            source: Source::Reading {
                corpus: None,
                image: listing.image.unwrap(),
                at: format!("{at:#x}"),
            },
        }),
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save {
            confirmed: Vec::new(),
        },
    })
    .unwrap();
    dir
}

fn function(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
}

/// The settings with decomp behind a filter that turns the commands matching `pattern`, one of the
/// shell's `case`, into comments.
fn without(dir: &std::path::Path, pattern: &str) -> Settings {
    let mut settings = support::settings();
    let wrapper = dir.join("decomp-without");
    let binary = settings
        .decomp
        .binary
        .to_string_lossy()
        .replace('\'', "'\\''");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nwhile IFS= read -r line; do\n\
             case \"$line\" in\n{pattern}) line='# dropped';;\nesac\n\
             printf '%s\\n' \"$line\"\ndone | '{binary}'\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    settings.decomp.binary = wrapper;
    settings
}

/// First's C and its `variable:` keys, read once `before` was.
fn answer(
    dir: &std::path::Path,
    settings: &Settings,
    before: Option<&str>,
) -> (String, Vec<String>) {
    let app = tiny::open(dir, settings).unwrap();
    if let Some(before) = before {
        app.function_c(app.revision(), &function(before)).unwrap();
    }
    let f = function(FIRST);
    let c = app.function_c(app.revision(), &f).unwrap();
    let text = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Ghidra's guess: decomp recovered"), "{text}");
    let keys = app
        .reading(app.revision(), &f)
        .unwrap()
        .items
        .iter()
        .filter(|i| i.key.starts_with("variable:"))
        .map(|i| i.key.clone())
        .collect();
    (text, keys)
}

#[test]
fn the_c_and_the_reading_keys_do_not_depend_on_what_was_read_before() {
    let dir = project();
    let (c, keys) = answer(&dir, &support::settings(), None);
    assert_eq!(
        1,
        c.lines().filter(|l| l.trim() == "uint64_t slot;").count(),
        "{c}"
    );
    assert!(keys.iter().any(|k| *k == "variable:xVar1"), "{keys:?}\n{c}");
    assert_eq!((c, keys), answer(&dir, &support::settings(), Some(SINK)));

    // The control: a callee left locked. The key a reading was opened for is gone.
    let control = without(&dir, "'prototype unlock'");
    let (c, keys) = answer(&dir, &control, None);
    let (after, keys_after) = answer(&dir, &control, Some(SINK));
    assert_ne!(c, after);
    assert!(keys.iter().any(|k| *k == "variable:xVar1"), "{keys:?}");
    assert!(
        keys_after.iter().any(|k| *k == "variable:uVar1"),
        "{keys_after:?}\n{after}"
    );
    assert!(
        !keys_after.contains(&"variable:xVar1".to_string()),
        "{keys_after:?}"
    );
}
