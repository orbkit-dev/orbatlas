// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-40, ABI-158: a FreeBSD page's sections as the paragraphs a person chooses to carry. The
//! page is one this test writes (its notice and its prose are ours, not FreeBSD's), so its answer is
//! known by construction. Each check beside the control that shows it failing. (What names/ carries
//! and what check refuses of it are atlas-choices'.)

use atlas_external::freebsd_carry;
use serde_json::json;

/// The notice the test's page carries: its own words, in the shape of a BSD notice.
const NOTICE: &str = ".\\\" Copyright (c) 2026 the ps4-abi test of decision-40.
.\\\" Written for this test: redistribute it as the BSD licence lets you.
.\\\"";

/// The page this test writes for unlink, shaped as FreeBSD 11's: a notice, a SYNOPSIS FreeBSD's
/// prototype agrees with, a DESCRIPTION of two paragraphs (unlink's, naming `path`; unlinkat's,
/// naming `fd`), and ERRORS of two paragraphs, each with its list (unlink's; unlinkat's, naming
/// `fd`, a `.Pp` inside its list that splits nothing).
fn page() -> String {
    format!(
        "{NOTICE}
.Dd September 29, 2026
.Dt UNLINK 2
.Os
.Sh NAME
.Nm unlink ,
.Nm unlinkat
.Nd remove the test's entry
.Sh SYNOPSIS
.Ft int
.Fn unlink \"const char *path\"
.Ft int
.Fn unlinkat \"int fd\" \"const char *path\"
.Sh DESCRIPTION
The
.Fn unlink
call of this test takes away the entry at
.Fa path .
.Pp
The
.Fn unlinkat
call takes it away relative to
.Fa fd .
.Sh RETURN VALUES
.Rv -std unlink
.Sh ERRORS
The
.Fn unlink
call fails if:
.Bl -tag -width Er
.It Bq Er ENOENT
Nothing is at
.Fa path .
.Pp
Not even a link.
.El
.Pp
The
.Fn unlinkat
call fails too if:
.Bl -tag -width Er
.It Bq Er EBADF
.Fa fd
is no descriptor.
.El
.Sh SEE ALSO
.Xr rmdir 2
"
    )
}

/// A section splits at a `.Pp` outside any list; a list stays with the paragraph that introduces
/// it, a `.Pp` inside it splitting nothing; an id is the paragraph's text's and nothing else's.
/// The control: the same lines with the list's `.Pp` taken out of the list split three ways.
#[test]
fn a_section_is_its_paragraphs_each_list_with_the_one_that_introduces_it() {
    let c = freebsd_carry::of_page(&page());
    let errors = &c.sections["ERRORS"];
    assert_eq!(2, errors.len(), "{errors:?}");
    assert!(errors[0].lines.iter().any(|l| l == "Not even a link."));
    assert!(errors[1].lines.iter().any(|l| l.contains("EBADF")));
    assert_eq!(2, c.sections["DESCRIPTION"].len());
    assert!(errors.iter().all(|p| freebsd_carry::is_paragraph_id(&p.id)));
    assert_ne!(errors[0].id, errors[1].id);
    // An edit of one paragraph changes its id and no other's.
    let edited = freebsd_carry::of_page(&page().replace("is no descriptor", "is not open"));
    assert_eq!(errors[0].id, edited.sections["ERRORS"][0].id);
    assert_ne!(errors[1].id, edited.sections["ERRORS"][1].id);
    let unlisted = freebsd_carry::of_page(
        &page().replace(".Pp\nNot even a link.\n.El", ".El\n.Pp\nNot even a link."),
    );
    assert_eq!(3, unlisted.sections["ERRORS"].len(), "control");
}

/// The paragraphs chosen by default are those naming no parameter the entry lacks.
#[test]
fn by_default_a_paragraph_naming_a_parameter_the_entry_lacks_is_not_chosen() {
    let c = freebsd_carry::of_page(&page());
    let entry = &json!({"function": "sceKernelUnlink", "params": [{"name": "path"}]});
    for s in ["DESCRIPTION", "ERRORS"] {
        assert_eq!(
            vec![c.sections[s][0].id.clone()],
            freebsd_carry::default_paragraphs(entry, &c.sections[s]),
            "{s}"
        );
    }
    let mut with_fd = entry.clone();
    with_fd["params"]
        .as_array_mut()
        .expect("params")
        .push(json!({"name": "fd"}));
    assert_eq!(
        2,
        freebsd_carry::default_paragraphs(&with_fd, &c.sections["ERRORS"]).len(),
        "control"
    );
}
