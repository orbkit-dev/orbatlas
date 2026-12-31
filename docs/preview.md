# The live preview (ATL-17)

What the window shows of the outputs, and the browser's preview of the site, are generated from the
session's names as they are now, unsaved edits included, by atlas-generate's own code: the code
`atlas-cli generate`, `manuals` and `site` run. Nothing is written to disk.

## One path

- names/ reaches the generator as a `NamesDir` (atlas-generate's `names_dir`): the directory, and
  each library open with unsaved edits as the text its save would write. An edited file is read in
  place of the one on disk by the same reader, so a preview is what the command writes after the
  save. With no edit it is what the command writes now, byte for byte (atlas-app's
  `tests/preview.rs` holds the header, a manual page and two site pages to atlas-cli's).
- The headers are `generate_roots` over one library (`atlas-cli generate --library <lib>`), from
  its inputs as read for its pages (`generate_read`). The manual pages are `manual_set`'s steps:
  each library read (`read_library`), every function declared (`declared_of`), one library's pages
  (`library_manuals`: its refusal, `library_refusal`, then each page, `function_manual`). A view
  showing one page has that page alone generated (`function_manual`), and the header block beside
  a declaration is `function_block`, the code every header writes a function's block with, from
  the same inputs (ATL-56.1); each is byte for byte its part of the whole output
  (atlas-generate's `tests/one_function.rs` over the reference, atlas-app's `tests/preview.rs`
  over tiny). The site is `reader::site`'s
  steps: what no names file changes (`Fixed`: the roots, FreeBSD's descriptions, the libc report),
  each library's `Part` and `assemble`, then one page rendered by `site::page`, which `render`
  renders every page through.
- The site's type pages (ATL-35, `types/<name>.html` and `types/index.html`) are `assemble`'s too:
  every structure names/ defines and every type a manual page or a field spells, described by
  `atlas_choices::described`, the path the decompiler's type card takes (names/' structures, the
  constant sets and C's fixed-width typedefs as `Told` tells them, a FreeBSD type carried from the
  pinned FreeBSD 11 headers by `Carrier`, laid out by the pinned clang, and `card` over both). A
  names/ structure's page says it is measured, with its header's asserts and its evidence, which
  the header's `/* evidence: abi.orbkit.dev/types/<name>.html#evidence */` links; a FreeBSD type's says
  `FreeBSD 11 <file>:<line>, laid out by the pinned clang; not measured on the console`; a type
  nothing describes says so and has no layout. The preview serves them as every other page.
- The library's own header is compiled alone for the console by the pinned clang
  (`x86_64-unknown-freebsd11`, freestanding, from its standard input): whether its
  `_Static_assert`s hold. A generator's refusal, such as a name contradicting the measurement, is
  shown in place of the output.

## FreeBSD's pages carried (ATL-36)

external/freebsd-man is what `atlas-cli external-freebsd-man` transposes from what names/ carries:
the sections carried from a FreeBSD page, the pages a person matched and the constant families the
sets take. The session transposes it itself, by that command's code
(`atlas_generate::outputs::freebsd_man_of`) over names/ with its edits, in memory and at once: the
preview reads the sections and the matches from it, and external/'s descriptions from the disk, so
nothing names/ carries is refused as not transposed. It is made in three parts, each kept by what
it reads and made again only when that moves (ATL-53): the pinned trees' descriptions and pages, by
the trees; the sections carried and the pages matched, by `freebsd_carry_key` (in a library that
carries or matches a page, every entry of a function that does, by its name, `when`,
`freebsd_page` and `carry`); and the constants, by every set's family. An edit of anything else
transposes nothing. The first is made on a thread of its own as the project opens, so a save after
edits that move none of them writes it without making it. A save writes it into external/freebsd-man/, the files the command writes, byte for
byte, and removes a section or a family nothing carries any more, so `atlas-cli external-freebsd-man
--check` is clean after it; the save's message names the files written. The check, in the session
and `atlas-cli check`, holds a carry to the pinned tree itself and never read external/ for it.

## What is generated again

atlas-app keeps each library's part by the revision of its names (`Session::open_revisions`; a
library not open has its file on disk) and generates it again only when that moves; its pages also
when the functions every library declares change. A library's refusal of its pages is asked once
for every page asked at a revision. The roots, each library's measurement and ps4libdoc's names of
its exports, FreeBSD's descriptions, the libc report and the availability are read once; the headers' archive is made again only when a header
changes. ⚠ A library's progress reads the names of the libraries
an argument's flow reaches; those are read again only with the library's own revision, so a flow
row of another library can lag until that library changes.

The first site page asks every library once (on orbdata, as long as `atlas-cli site`: about 20
seconds); after an edit only the library edited is read again.

The project's progress (each library's rows and mean, ATL-31) is atlas-api's `progress` query,
apart from `project`, which stays cheap. Each library is counted from the session's marks (ATL-78),
the function list's own: its row is the tally of its queue's groups, and a set's the tally of its
list's, unsaved edits included; one source, so a row never says other than the queue. Nothing is
read from include/, and no header or manual page is generated for it. A library whose marks are
not built for its revision is `computing`, shown meanwhile as last built: the ask that finds it so
builds nothing, the next builds one such library, and the function list builds the open one's as
it does anyway; a set is listed once none of its libraries is computing, its last count shown
until then. So the query answers at once after an edit, and the worker is held for one library at
a time. atlas-ui asks it after every other query the worker has, asks it again every 250 ms while
something is computing, and the project view shows a library computing dimmed, its old progress
beside "computing…". On orbdata (22 libraries) the first ask answers in about 1 ms, every library
is counted in about 1.8 seconds, an ask after an edit of libkernel answers in about 1 ms, and
libkernel's marks are built by its list (0.7 to 0.8 seconds) as without the progress.

## The window

- **Header** (the top bar's Header): the selected function's library, its headers as generated now, a file
  picker, the asserts' line, or the generator's refusal.
- **Manual**: a page of section 3 a header declares is generated now (`atlas-cli manuals`'s page,
  rendered by the pinned mandoc to Markdown); any other is FreeBSD's.
- **Preview in browser** (in Project) starts a server in the orbatlas binary, the first time, and opens
  the selected function's page in the browser.

## The server

std::net alone, in the orbatlas binary (crates/orbatlas/src/preview.rs): no new crate, so no
dependency rule changes.

- Bound to `127.0.0.1:0`: the loopback only, on a port the system picks, which the strip names.
- `Host` must be `127.0.0.1:<port>` or `localhost:<port>`, and an `Origin`, where a request sends
  one, `http://` and the same; anything else is 403. GET only (405); a path with `..` is 400.
- `/<path>` is the site's file, asked of the project through atlas-ui's `Asker` (the window's
  worker), `orbis-headers.tar.gz` (ATL-18) among them: the headers generated now and the libc
  report, archived as `atlas-cli site` archives them, as `application/gzip`;
  `/.preview/go/<key>` redirects to the page of the function identity retained by the window
  for that opaque key; `/.preview/revision` is
  the project's revision.
- Every HTML page carries a script that polls `/.preview/revision` each second and reloads the page
  when it moves. A refusal is a page that says it, and reloads the same way.
