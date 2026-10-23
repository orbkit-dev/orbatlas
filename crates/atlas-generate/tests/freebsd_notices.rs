// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

mod support;

use std::collections::BTreeMap;

use atlas_external::freebsd_doc::{self, Docs, Freebsd};
use atlas_generate::{generate, platform, reader};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const NOTICE: &str = ".\\\" Copyright (c) 2026 Synthetic manual authors.\n.\\\" Permission to redistribute this synthetic page is granted.\n";

#[test]
fn quoted_descriptions_keep_page_notices_through_headers_and_the_archive() {
    let scratch = support::Scratch::new("description-notices");
    let page = "lib/libc/sys/example.2";
    std::fs::create_dir_all(scratch.join("lib/libc/sys")).unwrap();
    let source = format!("{NOTICE}.Dd today\n.Dt EXAMPLE 2\n.Sh NAME\n.Nm example\n.Nd handle a synthetic example\n.Sh SYNOPSIS\n.Ft int\n.Fn example void\n");
    std::fs::write(scratch.join(page), &source).unwrap();
    let docs = Docs::default()
        .with_tree(&scratch.0, "synthetic", COMMIT)
        .unwrap();
    let description = docs.trees[0].descriptions["example"].clone();
    let quoted = freebsd_doc::block(
        None,
        Some(&Freebsd {
            description,
            how: "synthetic match".into(),
        }),
        &[],
        false,
    )
    .unwrap()
    .join("\n");
    assert!(quoted.contains("LICENSE-FreeBSD"));
    let mut headers = BTreeMap::from([("example.h".into(), quoted.clone())]);
    let notices = generate::header_notices(&docs, &headers).unwrap().render();
    assert!(notices.contains(&format!("== {page} at {COMMIT}")));
    assert!(notices.contains("Copyright (c) 2026 Synthetic manual authors."));
    // A live, personally matched page need not have an entry in descriptions.tsv yet.
    let mut live = docs.clone();
    live.trees[0].descriptions.clear();
    assert_eq!(
        notices,
        generate::header_notices(&live, &headers).unwrap().render()
    );
    live.trees.clear();
    assert!(generate::header_notices(&live, &headers).is_err());
    assert_eq!(
        notices,
        generate::header_notices(&docs, &headers).unwrap().render()
    );
    headers.insert("LICENSE-FreeBSD".into(), notices.clone());
    let include = reader::include_of(platform::ORBIS, &headers);
    let archive = reader::archive_of(&include, b"synthetic report").unwrap();
    assert_eq!(
        archive,
        reader::archive_of(&include, b"synthetic report").unwrap()
    );
    let held = atlas_generate::archive::read(&archive).unwrap();
    assert_eq!(held["include/LICENSE-FreeBSD"], notices.as_bytes());
    assert_eq!(held["include/orbis/example.h"], quoted.as_bytes());

    // Without the quoted block, the page's text and its notice are both absent.
    let own = BTreeMap::from([("example.h".into(), "/* A person's own text. */".into())]);
    assert!(generate::header_notices(&docs, &own)
        .unwrap()
        .render()
        .is_empty());
    // Taking away that page's notice must fail collection, rather than silently ship its text.
    std::fs::write(scratch.join(page), source.replace(NOTICE, "")).unwrap();
    assert!(generate::header_notices(&docs, &headers).is_err());
    let mut without_notice = include;
    without_notice.remove("include/LICENSE-FreeBSD");
    let broken = atlas_generate::archive::read(
        &reader::archive_of(&without_notice, b"synthetic report").unwrap(),
    )
    .unwrap();
    assert!(!broken.contains_key("include/LICENSE-FreeBSD"));
}
