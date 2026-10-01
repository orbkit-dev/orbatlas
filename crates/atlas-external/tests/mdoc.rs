// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-66: mdoc rendered to text, on pages built for the test and on FreeBSD's own from the pinned
//! trees. Each check has its control.

mod support;

use atlas_external::mdoc::{description, render};

/// A page whose rendering the test chose: a heading, two paragraphs, a tag list, a bullet list, a
/// literal display and the function, argument and cross-reference macros.
const PAGE: &str = r#".\" a comment the rendering drops
.Dd September 25, 2026
.Dt FROB 2
.Os
.Sh NAME
.Nm frob , unfrob
.Nd turn a widget \(em or two
.Sh SYNOPSIS
.In sys/frob.h
.Ft int
.Fn frob "int fd" "void *buf" "..."
.Ft void
.Fo unfrob
.Fa "void (*cb)(int)"
.Fc
.Sh DESCRIPTION
The
.Fn frob
function turns the widget open on
.Fa fd ,
as
.Xr open 2
does.
.Pp
A second paragraph.
.Bl -tag -width [EINVAL]
.It Bq Er EINVAL
The argument
.Fa buf
is
.Dv NULL .
.It Bq Er ENAMETOOLONGER
A tag too wide to sit beside its body.
.El
.Bl -bullet -compact
.It
first
.It
second
.El
.Bd -literal -offset indent
FROB_A	one
FROB_B	two
.Ed
.Sh SEE ALSO
.Xr close 2 ,
.Xr read 2
"#;

#[test]
fn a_page_built_for_the_test_renders_its_sections_paragraphs_and_lists() {
    let page = render(PAGE);
    assert!(page.unknown.is_empty(), "{:?}", page.unknown);
    assert_eq!(Some("FROB(2)".to_string()), page.title);
    assert_eq!(vec!["frob", "unfrob"], page.names);
    assert_eq!(Some("turn a widget — or two".to_string()), page.description);
    let text = page.text(80);
    let expected = [
        "NAME",
        "    frob, unfrob — turn a widget — or two",
        "",
        "SYNOPSIS",
        "    #include <sys/frob.h>",
        "",
        "    int",
        "    frob(int fd, void *buf, ...);",
        "",
        "    void",
        "    unfrob(void (*cb)(int));",
        "",
        "DESCRIPTION",
        "    The frob() function turns the widget open on fd, as open(2) does.",
        "",
        "    A second paragraph.",
        "",
        "    [EINVAL]  The argument buf is NULL.",
        "",
        "    [ENAMETOOLONGER]",
        "              A tag too wide to sit beside its body.",
        "    • first",
        "    • second",
        "",
        "          FROB_A  one",
        "          FROB_B  two",
        "",
        "SEE ALSO",
        "    close(2), read(2)",
    ];
    assert_eq!(expected.to_vec(), text, "\n{}", text.join("\n"));
}

/// A paragraph wider than the width is filled under its indent, and a tag's body continues under
/// the body, not under the tag. The control: at a width it fits in, it is one line.
#[test]
fn a_paragraph_is_filled_under_its_indent() {
    let page = render(
        ".Sh DESCRIPTION\n.Bl -tag -width 6n\n.It FOO\none two three four five six seven eight nine\n.El\n",
    );
    assert!(page.unknown.is_empty(), "{:?}", page.unknown);
    let narrow = page.text(30);
    assert_eq!(
        vec![
            "DESCRIPTION",
            "",
            "    FOO   one two three four",
            "          five six seven eight",
            "          nine",
        ],
        narrow
    );
    let wide = page.text(200);
    assert_eq!(
        vec![
            "DESCRIPTION",
            "",
            "    FOO   one two three four five six seven eight nine"
        ],
        wide
    );
}

/// A macro the renderer does not know is shown as written and reported, never dropped. The control:
/// the same page without it reports nothing, and its text is not there.
#[test]
fn an_unknown_macro_is_shown_as_written() {
    let planted = format!("{PAGE}.Zz some words\nafter it\n");
    let page = render(&planted);
    assert_eq!(1, page.unknown.len(), "{:?}", page.unknown);
    assert!(page.unknown[0].contains(".Zz some words"));
    let text = page.text(80);
    assert!(
        text.iter().any(|l| l.trim() == ".Zz some words"),
        "{text:?}"
    );
    assert!(text.iter().any(|l| l.trim() == "after it"), "{text:?}");

    let clean = render(PAGE);
    assert!(clean.unknown.is_empty());
    assert!(!clean.text(80).iter().any(|l| l.contains("Zz")));
}

/// An escape it does not know is kept too, and reported. The control: a known one is resolved.
#[test]
fn an_unknown_escape_is_shown_as_written() {
    let page = render(".Sh X\na \\(zz b \\(em c\n");
    assert_eq!(vec!["escape \\(zz".to_string()], page.unknown);
    assert_eq!("    a \\(zz b — c", page.text(80)[1]);
}

/// The `.Nd` line is exposed on its own, for ps4-abi ABI-45. The control: a page without one has none.
#[test]
fn the_description_line_is_read_alone() {
    assert_eq!(
        Some("turn a widget — or two".to_string()),
        description(PAGE)
    );
    assert_eq!(None, description(".Sh NAME\n.Nm frob\n"));
}

/// Enclosures stop before trailing punctuation, `Ns` joins, and quoted punctuation is a word.
#[test]
fn enclosures_and_spacing_follow_mdoc() {
    let page = render(
        ".Sh X\n.Pq Dq super .\n.Fn write Ns ing\n.Em or Ns 'ing\n.Fa \".\"\n.Fx 8.0 .\n.St -p1003.1-2008 .\n",
    );
    assert!(page.unknown.is_empty(), "{:?}", page.unknown);
    assert_eq!(
        "    (“super”). write()ing or'ing . FreeBSD 8.0. IEEE Std 1003.1-2008 (“POSIX.1”).",
        page.text(200)[1]
    );
}

/// Criterion 2: open, mmap and pthread_create from every pinned tree render without an unknown
/// macro. ⚠ A tree not fetched is a failure, never a skip. The control: the same page with one
/// planted macro reports exactly it, so the check is live on the real input.
#[test]
fn freebsds_pages_render_without_an_unknown_macro() {
    for tree in atlas_testkit::pins::trees::<atlas_external::Tree>() {
        let dir = tree.checkout().expect("fetched").to_path_buf();
        for (page, name, include) in [
            ("lib/libc/sys/open.2", "open", "#include <fcntl.h>"),
            ("lib/libc/sys/mmap.2", "mmap", "#include <sys/mman.h>"),
            (
                "share/man/man3/pthread_create.3",
                "pthread_create",
                "#include <pthread.h>",
            ),
        ] {
            let path = dir.join(page);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let rendered = render(&text);
            assert!(
                rendered.unknown.is_empty(),
                "{} at {}: {:?}",
                page,
                tree.label(),
                rendered.unknown
            );
            assert!(rendered.names.iter().any(|n| n == name), "{page}");
            assert!(rendered.description.is_some(), "{page}");
            let lines = rendered.text(200);
            for heading in ["NAME", "SYNOPSIS", "DESCRIPTION", "ERRORS", "SEE ALSO"] {
                assert!(lines.iter().any(|l| l == heading), "{page}: {heading}");
            }
            assert!(lines.iter().any(|l| l.trim() == include), "{page}");
            assert!(
                lines
                    .iter()
                    .any(|l| l.trim_start().starts_with(&format!("{name}(")) && l.ends_with(");")),
                "{page}: no prototype\n{}",
                lines.join("\n")
            );
            // Every ERRORS item is a bracketed error number beside or above its body.
            assert!(
                lines.iter().any(|l| l.trim_start().starts_with("[E")),
                "{page}"
            );

            let planted = render(&format!("{text}.Zz planted\n"));
            assert_eq!(1, planted.unknown.len(), "{page}: {:?}", planted.unknown);
        }
    }
}
