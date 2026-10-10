---
id: decision-17
title: >-
  Sony's kernel errors reach the headers as FreeBSD's error numbers under the
  measured mask, and an errno-wrapper's ERRORS are written as the values it
  returns
date: '2026-10-09 17:44'
status: accepted
---
## Context

A function inherited from FreeBSD is measured as an errno-wrapper (ps4-abi ABI-43, ABI-92): it calls
FreeBSD's code and, where that fails, returns `0x80020000 | errno` in eax in place of setting errno
through `__error`. Its manual page could only say FreeBSD's names (`[EINVAL]`) or nothing, and the
caller compares against a number. The owner, 2026-10-09: such a function's ERRORS are filled from
FreeBSD's page, each error as the value a caller gets back (EINVAL as 0x80020016), and the headers
keep a table mapping Sony's kernel errors to FreeBSD's error numbers. Sony's own functions' errors
are not deduced (ATL-58). Constants in general reach the headers later, by a decision of their own
(docs/ui/redesign.md 11.2): these are the first.

## Decision

- **orbis/kernel_error.h.** `atlas-cli generate` writes `include/orbis/kernel_error.h` beside
  `types.h`: `#define ORBIS_KERNEL_ERROR(e) (0x80020000 | (e))`, and one
  `ORBIS_KERNEL_ERROR_<E>` per error number of `sys/sys/errno.h` of the first tree pins.toml pins
  (FreeBSD 11): a name and a positive number, or another name for one (`EWOULDBLOCK`, defined as
  `ORBIS_KERNEL_ERROR_EAGAIN`). The kernel's own numbers (`ERESTART`, negative) and `ELAST` are no
  error a call returns and are left out. Each line's comment gives the value, errno.h's line and
  its comment. `--check`, the site (which offers every file of include/orbis/ and its archive) and
  the tests' shared outputs take it as they take every header.
- **Its provenance says what is measured and what is not.** The mask is measured: the
  errno-wrapper template reads the failure path returning `0x80020000 | errno`. That Sony numbers
  its errors as FreeBSD does is not measured until a console run returns one; the header says so in
  those words. The names, numbers and comments are FreeBSD's: errno.h's notice is reproduced whole
  in the header's comment, as a manual page carrying FreeBSD's text holds its page's notice in its
  source (ps4-abi decision-40); the file is the one place they are distributed from.
- **An errno-wrapper's ERRORS, entry by entry.** For a function whose measurement records the
  errno-wrapper template, the ERRORS step proposes the ERRORS list of the FreeBSD page matched to
  it, each entry as its constant and value with FreeBSD's text. A person accepts it whole (the
  entries naming no parameter the function lacks) or entry by entry. names/ records the choice as
  `carry: [{"section": "ERRORS", "errors": ["EINVAL", "EFAULT#2"]}]`: each entry by its error, the
  n-th entry of one error on the page `<error>#<n>` (docs/names-schema.md); the text is carried
  from the transposed page as any carried section is (decision-40), its notice with it. A carry by
  paragraph of such a function's ERRORS still reads, and is written by entry at its next edit.
- **The manual page shows them so.** Each error a measured errno-wrapper's ERRORS lists, carried or
  its own (`errors`), is written `ORBIS_KERNEL_ERROR_EINVAL (0x80020016)`, under one sentence
  naming the header (`On failure it returns one of these (orbis/kernel_error.h):`), and
  orbis/kernel_error.h joins SYNOPSIS. Under carried entries one sentence says whose they are, from
  which page at which commit, where the page's notice is, and that which of them the console
  returns is not measured (`The entry above is FreeBSD's, from munmap(2) at 5ed7eb0d97ba; its
  notice is in man/LICENSE-FreeBSD. Which of them the console returns is not measured.`; owner,
  2026-10-10: facts, not history).
- **check.** An entry by entry carry on a function that is no measured errno-wrapper is refused
  (`carry-errors-not-errno-wrapper`); a wrapper's error errno.h does not define, carried or its own,
  is refused (`unknown-errno`); an entry the page does not list (`carry-error-gone`) and one naming
  a parameter the function lacks (`carry-unknown-parameter`) are refused as a paragraph is.
- **Anything else as before.** A function that is no measured errno-wrapper, matched to a FreeBSD
  page, is proposed the page's ERRORS as FreeBSD writes it, paragraph by paragraph (ps4-abi
  decision-40), never as values it returns; a code Sony's own function returns is a person's to
  name (ATL-58). (Corrected 2026-10-10: the owner never asked for no proposal there.)

## Alternatives

- Copy FreeBSD's text into names/ `errors` as a person's: FreeBSD's prose would leave the carried
  sections' licence marking and reach names/ unmarked.
- Key the entries by a hash of their lines, as paragraphs are: robust to a page's edit, unreadable
  in a review of names/. An entry's text changes only when the pin moves, and that is reviewed.
- Spell each value in place (`0x80020016`) and keep no header: the caller compares against a number
  with no name, and the claim that Sony's numbers are FreeBSD's would be repeated, not said once.

## Consequences

- include/orbis/ holds one more file; outputs.sha256 is recorded again, and the manual pages of
  libkernel's errno-wrappers that carry ERRORS (sceKernelFstat) show the values.
- The constants of decision-41's families still reach no header; that waits for its own decision.
- When a console run returns a kernel error, the header's provenance line on the numbering changes
  with it.
