// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

mod support;

use atlas_external::freebsd_notice::Notices;
use support::Scratch;

const NOTICE: &str = ".\\\" Copyright (c) 2026 Synthetic notice authors.\n\
.\\\" Permission to redistribute this test text is granted.\n\
.\\\" This test text has no warranty.\n";

#[test]
fn notices_keep_each_page_and_deduplicate_shared_blocks_in_stable_order() {
    let scratch = Scratch::new("page-notices");
    let tree = atlas_external::Tree {
        name: "synthetic".into(),
        commit: "0123456789abcdef0123456789abcdef01234567".into(),
        dir: scratch.0.clone(),
    };
    for name in ["one.2", "two.3"] {
        std::fs::write(tree.dir.join(name), format!("{NOTICE}.Dd today\n"))
            .expect("a synthetic page");
    }
    let collect = |pages: &[&str]| {
        let mut notices = Notices::default();
        for page in pages {
            notices.read(&tree, page).expect("read a synthetic page");
        }
        notices
    };
    let notices = collect(&["two.3", "one.2", "two.3"]);
    let text = notices.render();
    assert_eq!(text, collect(&["one.2", "two.3"]).render());
    assert_eq!(1, text.matches("Copyright (c)").count());
    for page in ["one.2", "two.3"] {
        assert!(text.contains(&format!("== {page} at {}", tree.commit)));
    }
    assert!(text.contains("Permission to redistribute this test text is granted."));
    assert!(text.contains("This test text has no warranty."));
    assert!(!text.contains(".Dd"));
    let mut joined = collect(&["one.2"]);
    joined.extend(&collect(&["two.3"]));
    joined.extend(&notices);
    assert_eq!(text, joined.render());

    // A removed page's notice must fail the same expected-output check, even when another
    // page still carries the shared block: the source-to-notice association matters too.
    std::fs::write(tree.dir.join("two.3"), ".Dd today\n").expect("remove one notice");
    assert!(Notices::default().read(&tree, "two.3").is_err());
    assert_ne!(text, collect(&["one.2"]).render());
    assert!(Notices::default().read(&tree, "absent.2").is_err());

    // Distinct blocks stay distinct; a shared author alone does not make notices identical.
    let changed = NOTICE.replace("no warranty", "a different disclaimer");
    std::fs::write(tree.dir.join("two.3"), format!("{changed}.Dd today\n"))
        .expect("change the second notice");
    let distinct = collect(&["one.2", "two.3"]).render();
    assert_eq!(2, distinct.matches("Copyright (c)").count());
    assert!(distinct.contains("This test text has a different disclaimer."));
    assert_ne!(text, distinct);
}

#[test]
fn missing_page_terms_use_copyright_from_the_pinned_git_blob() {
    let scratch = Scratch::new("fallback-notices");
    let run = |args: &[&str]| {
        let output = atlas_testkit::git::git()
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .current_dir(&scratch.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    run(&["init"]);
    std::fs::write(
        scratch.0.join("COPYRIGHT"),
        "Synthetic fallback permission.\n",
    )
    .unwrap();
    run(&["add", "COPYRIGHT"]);
    run(&[
        "-c",
        "user.name=Synthetic",
        "-c",
        "user.email=synthetic@example.invalid",
        "commit",
        "-m",
        "synthetic terms",
    ]);
    let tree = atlas_external::Tree {
        name: "synthetic".into(),
        commit: run(&["rev-parse", "HEAD"]).trim().into(),
        dir: scratch.0.clone(),
    };
    // The sparse working tree need not contain COPYRIGHT. Its committed blob supplies terms.
    std::fs::remove_file(tree.dir.join("COPYRIGHT")).unwrap();
    for page in ["one.2", "two.2"] {
        std::fs::write(tree.dir.join(page), ".\\\" $FreeBSD$\n.Dd today\n").unwrap();
    }
    let mut notices = Notices::default();
    notices.read(&tree, "two.2").unwrap();
    notices.read(&tree, "one.2").unwrap();
    let text = notices.render();
    assert_eq!(text.matches("Synthetic fallback permission.").count(), 1);
    assert!(text.contains("== one.2 at"));
    assert!(text.contains("== two.2 at"));
    assert!(text.contains("COPYRIGHT supplies the terms"));
    // Removing the fallback blob at another pinned commit must refuse the same pages.
    run(&["rm", "--cached", "COPYRIGHT"]);
    run(&[
        "-c",
        "user.name=Synthetic",
        "-c",
        "user.email=synthetic@example.invalid",
        "commit",
        "-m",
        "remove terms",
    ]);
    let broken = atlas_external::Tree {
        commit: run(&["rev-parse", "HEAD"]).trim().into(),
        ..tree.clone()
    };
    assert!(Notices::default().read(&broken, "one.2").is_err());
    // A page's own public-domain statement needs no fallback and keeps its wording.
    std::fs::write(
        tree.dir.join("own.2"),
        ".\\\" This synthetic page is public domain.\n.Dd today\n",
    )
    .unwrap();
    let mut own = Notices::default();
    own.read(&broken, "own.2").unwrap();
    assert!(own
        .render()
        .contains("This synthetic page is public domain."));
    assert!(!own.render().contains("COPYRIGHT supplies"));
}

#[test]
fn transposed_descriptions_keep_their_source_notices_beside_the_tsv() {
    let scratch = Scratch::new("transposed-notices");
    let page = "lib/libc/sys/example.2";
    std::fs::create_dir_all(scratch.0.join("lib/libc/sys")).unwrap();
    let source = format!("{NOTICE}.Dd today\n.Dt EXAMPLE 2\n.Sh NAME\n.Nm example\n.Nd handle a synthetic example\n.Sh SYNOPSIS\n.Ft int\n.Fn example void\n");
    std::fs::write(scratch.0.join(page), &source).unwrap();
    let tree = atlas_external::Tree {
        name: "synthetic".into(),
        commit: "0123456789abcdef0123456789abcdef01234567".into(),
        dir: scratch.0.clone(),
    };
    let files = atlas_external::freebsd_doc::transpose(std::slice::from_ref(&tree)).unwrap();
    assert!(files["descriptions.tsv"].contains("handle a synthetic example"));
    assert!(files["LICENSE-FreeBSD"].contains("Synthetic notice authors"));
    assert!(files["LICENSE-FreeBSD"].contains(page));
    assert_eq!(
        files,
        atlas_external::freebsd_doc::transpose(std::slice::from_ref(&tree)).unwrap()
    );
    for (name, text) in &files {
        std::fs::write(scratch.0.join(name), text).unwrap();
    }
    assert!(atlas_external::freebsd_doc::stale(&scratch.0, &files).is_empty());
    std::fs::remove_file(scratch.0.join("LICENSE-FreeBSD")).unwrap();
    assert_eq!(
        atlas_external::freebsd_doc::stale(&scratch.0, &files).len(),
        1
    );
    std::fs::write(scratch.0.join(page), source.replace(NOTICE, "")).unwrap();
    assert!(atlas_external::freebsd_doc::transpose(&[tree]).is_err());
}
