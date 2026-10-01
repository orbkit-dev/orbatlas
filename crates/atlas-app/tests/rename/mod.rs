// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! sceKernelRename's shape (`abi-core/tests/synthetic/rename-like.json`: floor 2, ceiling 3) laid
//! over a scratch copy of libSceIme's measurement, and a names entry `int sceKernelRename(char *from,
//! char *to)` from FreeBSD's syscalls.master:270 with no arity: what the arity and the steps tests
//! work on (ps4-abi decision-39, ABI-157, ABI-136.17).
#![allow(dead_code)]

use std::path::PathBuf;

use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_choices::names;
use atlas_shared::nid;
use serde_json::Value;

pub const RENAME: &str = "sceKernelRename";
pub const SOURCE: &str =
    "freebsd 5ed7eb0d97ba4436218e810f61bd059acba984c2 sys/kern/syscalls.master:270";

fn root() -> PathBuf {
    crate::support::root().to_path_buf()
}

pub struct Tree(pub PathBuf);

impl Tree {
    pub fn new(name: &str) -> Tree {
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-arity-{name}-{}",
            std::process::id()
        ));
        for sub in ["names", "measured"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        let read = |p: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(root().join(p)).expect("read"))
                .expect("JSON")
        };
        let mut measured = read("measured/libSceIme.json");
        measured["functions"][nid(RENAME)] = serde_json::from_str(
            &std::fs::read_to_string(atlas_testkit::synthetic("rename-like.json")).expect("read"),
        )
        .expect("JSON");
        std::fs::write(dir.join("measured/libSceIme.json"), measured.to_string()).expect("write");
        let source = "{\"for\": [\"name\", \"type\"], \"kind\": \"freebsd\", \"commit\": \
             \"5ed7eb0d97ba4436218e810f61bd059acba984c2\", \"at\": \"sys/kern/syscalls.master:270\"}";
        let names = format!(
            "schema: \"{}\"\nlibrary: \"libSceIme\"\n\nfunctions:\n- function: \"{RENAME}\"\n  \
             returns: \"int\"\n  params:\n  - {{\"name\": \"from\", \"type\": \"char *\", \
             \"sources\": [{source}]}}\n  - {{\"name\": \"to\", \"type\": \"char *\", \"sources\": \
             [{source}]}}\n  sources:\n  - {}\n",
            names::SCHEMA,
            source.replace("\"name\", \"type\"", "\"returns\"")
        );
        std::fs::write(dir.join("names/libSceIme.yaml"), names).expect("write");
        Tree(dir)
    }

    pub fn wb(&self) -> Workbench {
        let path = NamesPath::new(self.0.join("names/libSceIme.yaml")).expect("a names path");
        let session = Session::open(path, &self.0.join("measured/libSceIme.json"))
            .expect("opens")
            .with_tools(super::support::tools().clone());
        let wb = Workbench::new(session);
        assert!(
            wb.marks().rows.iter().any(|r| r.nid == nid(RENAME)),
            "the function is measured"
        );
        wb
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
