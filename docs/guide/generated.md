# What is generated

From names/ and measured/, orbatlas generates three things: the headers, the manual pages and the
site. The window shows each of them as it would be generated now ([The header and the live
preview](header.md)). atlas-cli writes them, in the project's directory:

```sh
atlas-cli generate [--library <name>]... [--out <include>] [--check] # the headers
atlas-cli manuals [--out <man>] [--check]                           # the manual pages
atlas-cli site --out <dir> [--include <dir>] [--check]              # the site
atlas-cli libc-report [--out <file>] [--check]                      # the libc report
```

`--check` compares the output with what is there, reports each difference, and writes nothing.
The outputs are published in orbabi. Nothing is generated into the project itself.

## Two platforms

PS4 and PS5 each have a tree of their own. `generate` writes `include/orbis/` from
measured/ps4/ and names/, and `include/prospero/` from measured/ps5/ and names/ps5/, wherever the
project holds anything of PS5. Each tree has its own `types.h`, `kernel_error.h` and
`availability.json`; nothing of PS5's includes `orbis/`, and nothing of PS4's is used for PS5
without a measurement or a choice. `--out` names `include/`, the parent of both trees; an `--out`
that names a tree itself is refused. A program includes [the common headers](#the-common-headers)
beside the trees, which choose between them. `manuals` writes `man/orbis/man3/` and
`man/prospero/man3/`, each tree with its `LICENSE-FreeBSD`. `--check` holds both trees and the
common headers, and reports a tree of a platform the project no longer holds.

A measurement of one platform in the other's root (a PS4 image in measured/ps5/) is refused, so
its facts never reach the other tree. PS5 has no syscall table and no kernel error map yet:
`prospero/kernel_error.h` names no error and says why, and a PS5 errno-wrapper's manual page
lists its errors by FreeBSD's names, saying they are not mapped. In `<lib>.names.h`, ps4libdoc's
firmwares are PS4's: a PS5 row says which PS4 dumps list the name and dates nothing. A name ps4libdoc
does not give and ps5rs does is marked *from ps5rs*, and the header names that list, its commit and its
authors; `availability.json` holds it under `ps5rs`, and the site's footer credits it. A PS5
manual page dates nothing by them either: only an entry taken from PS4 (`from: "ps4"`) says, in
its HISTORY, that it is PS4's and what PS4's dumps list, and its EVIDENCE says where it was
taken from. On the site, a PS5 function's availability calls the row "ps4libdoc's PS4 dumps".

## The common headers

A program for both consoles includes `<orbabi/<library>.h>`. `generate` writes one into
`include/orbabi/` for each library that has a header on either platform. It declares nothing: it
includes the console's own header, `<orbis/…>` where `__ORBIS__` is defined (PS4) and
`<prospero/…>` where `__PROSPERO__` is (PS5). orbsdk's compiler for each console defines its macro.
The build stops with an `#error` that says why where neither macro is defined, where both are, and
where the library has no header for that console. No declaration is merged, because some functions
and structures differ between the consoles.

- **One name for a library with two.** PS5's native build of a library may have a name of its own:
  `<orbabi/libSceSaveData.h>` stands for PS5's `libSceSaveData_native`, and
  `<orbabi/libSceMsgDialog.h>` for `libSceMsgDialog.native`. Two measured facts make such a pair:
  the library's image is the file `<X>.native.sprx` ([measure.md](../measure.md#a-librarys-native-file)),
  and it shares an export with the other console's library `<X>`. A library without both keeps its
  own name. Nobody writes the pairs down. Two libraries of one console with one common name are
  refused.
- **The real names** are in `include/orbabi/libraries.json` (`orbatlas-common-headers/1`), for a
  script that links. `headers` has a key per common header (`orbabi/libSceSaveData.h`), and under
  it `ps4` and `ps5`, each only where that console has the header: its own `header`, the
  `libraries` it has a section for, the `module` and the `image` file.
- **What has a common header.** A library's own header, a system image's (`libkernel_sys.h`), and
  `libkernel.unprefixed.h`: a program includes that one explicitly for its declarations, so
  without a common one it would need the `#ifdef` again. On a console where no such function is
  declared it is an `#error`, as any other. Three kinds of file have none: `<lib>.names.h` is for
  tools, each console's headers include their own `types.h`, and only PS4's `kernel_error.h` names
  any error.
- **A header left behind.** `generate` deletes nothing. A file in one of the trees that it does not
  write stays where it is, and `--check` reports it until somebody removes it. So a common header
  stays, and still compiles, when its library gets a partner of another name: the pair's header is
  written under the common name, beside the old one.

`generate --library` writes no common header, because each needs both trees. The manual pages, the
site and its archive still name and hold the consoles' own headers.

## The kernel summary

`generate` also writes five files into each tree, beside `availability.json`. They say which
kernel interfaces the platform's measured libraries use. The summary records numbers only. It
never says what a number or a command does.
[kernel-summary-schema.md](../kernel-summary-schema.md) specifies the files
(`orbatlas-kernel-summary/2`).

- `kernel-interfaces.json` lists each syscall number with every measured function that reaches
  it, and how the library file says it does (`run`, `stub_call`, `stub`, `gate_arm`). It also
  lists each ioctl command, decoded by FreeBSD's `sys/sys/ioccom.h` (direction, size, group,
  number), with every function whose run stored into the command's argument. A function's name
  comes from names/ only; a function names/ does not name is listed by its NID.
- `kernel-syscalls.csv` holds the same syscall rows, flattened: one row for each number and
  function.
- `kernel-ioctls.csv` holds the same ioctl rows, flattened: one row for each command and use.
- From the kernel records' stage 3 sections (what each image passes at a call of a watched
  function, docs/measure.md), the JSON also lists the device paths opened and the `/dev/` strings
  no call is seen to open, each ioctl command with the paths its fd was opened from, the sysctl
  MIBs and names, mmap's protections and flags, the names given to named objects, and what is not
  read, counted by reason, and each site not read with its image, function, callee and reason
  (ATL-97). `kernel-devices.csv`, `kernel-sysctls.csv` and `kernel-not-read.csv` hold the
  device, sysctl and not-read rows, flattened.

Each tree's summary is read from its own platform's newest root only. The files are always
written, and where a root has no library file their lists are empty. `--check` holds them the
same way it holds the headers.

## The headers

Each generated header opens with one provenance block. The block says:

- the header was generated by orbatlas from the data's commit (the project's `HEAD`), or *with
  uncommitted changes* when a data directory differs from that commit or a names file has unsaved
  edits;
- the data was measured by the orbatlas `orbatlas.toml` records, at the measuring digest the
  library's files record together (each records its kind's, docs/measure.md);
- counts, widths, offsets and sizes are measured from the console's binaries, and names and types
  are a person's choices, sourced in names/;
- the evidence for each declaration is on the site and in its manual page's EVIDENCE section;
- do not edit the header: regenerate it with `atlas-cli generate`.

Each declaration then carries one link to its evidence:

```c
/* evidence: abi.orbkit.dev/libSceTiny/sceTinyTakesPath.html#evidence */
int32_t sceTinyTakesPath(const char *path);
```

A structure links its type page, `abi.orbkit.dev/types/<name>.html#evidence`. The site is published
at `abi.orbkit.dev`. Where a prototype claims more than the measurement proves, a one-line note says
so (for example, an arity that no caller bounds). A function nothing measured stays `name()`, with no
comment. Every measured count, width, offset and size is a `_Static_assert`: a wrong number stops the
build at the line that names it.

### Kernel errors

`orbis/kernel_error.h` names what a function inherited from FreeBSD returns on failure, on PS4. Such a
function is measured as an errno-wrapper: where FreeBSD would set `errno`, it returns
`0x80020000 | errno` instead. The header defines `ORBIS_KERNEL_ERROR(e)` and one constant for each
error number of FreeBSD 11's `sys/sys/errno.h`:

```c
#define ORBIS_KERNEL_ERROR(e) (0x80020000 | (e))
#define ORBIS_KERNEL_ERROR_EINVAL ORBIS_KERNEL_ERROR(22) /* 0x80020016, errno.h:73: Invalid argument */
```

The mask is measured. Sony's numbering is FreeBSD's only as far as nothing has contradicted it: no
console run has returned one of these yet, and the header says so. Such a function's manual page
lists its errors by these names, with their values ([Steps](steps.md)).

### Constants

A library's families of names ([Constants](constants.md)) are written after its declarations, in
a section of their own outside `extern "C"`. A family whose names are FreeBSD's is reached by
including FreeBSD's header, never copied; each name of your own is a `#define`, with the source
names/ records for it:

```c
/* --- constants --------------------------------------------------------------- */

/* clockid (names/libSceTiny.yaml constants[0]): its names CLOCK_* are FreeBSD's, 14 #define(s) of
 * sys/sys/time.h of FreeBSD 11 @ 5ed7eb0d97ba (pins.toml), reached by including <sys/time.h> and not
 * repeated here (decision-19).
 */
#include <sys/time.h>
/* clockid (names/libSceTiny.yaml constants[0]): a person's names for its values, each with its source.
 */
#define SCE_CLOCK_EXAMPLE 16 /* values[0] -- value: reading libSceTiny.sprx 0x0 */
```

A name of your own that a pinned FreeBSD header already defines is refused (`freebsd-name`).

### Error codes

Each error code a function's entry holds with Sony's name for it ([the steps](steps.md#sonys-names-of-the-error-codes-it-returns))
is defined once in its library's header, after the constants, outside `extern "C"`, in a section
of its own (`/* --- error codes */`): `#define SCE_TINY_ERROR_ONE` and its value, with the
functions that return it and the name's source (the assembly, the platform and firmware, the value
and the enum) on its line. Only the codes the entries hold: never Sony's table. Each platform's
header names a code by its own platform's image. The function's manual page lists the code under
ERRORS by its name and value, and the site shows that page.

A name that would be defined twice (a name of two values, a value of two names, a name the header
has already) is refused (`error-name-conflict`), and so is one a pinned FreeBSD header defines
(`freebsd-name`).

## The site

`atlas-cli site` writes a static site:

- an **index**, with every library, its state and its progress;
- a **page per library**, its functions sorted by how much is known: ready first, then named with
  every parameter named and typed, then named, then measured only, then nothing; by name within
  each group, each with its state as a badge;
- a **page per function**, with its declaration, its manual page and its **EVIDENCE**; a function
  on both platforms has one page, PS4's section and PS5's side by side, each with its own
  evidence (`#evidence`, `#evidence-ps5`), header and manual page. The index, a library's page and
  a type's page have a section per platform the same way;
- a **page per type** (`types/<name>.html`, and `types/index.html`): every structure names/
  defines, and every type a prototype, a field or a manual page uses. A names/ structure's page
  says it is measured, with its header's asserts and its evidence. A FreeBSD type's page says it
  comes from FreeBSD 11 (the file and the line), is laid out by the pinned clang, and is not
  measured on the console. A type that nothing describes says so, and has no layout. Types in
  prototypes, fields and manual pages link to their pages;
- a **page of kernel interfaces** (`kernel-interfaces.html`), read from each tree's
  `kernel-interfaces.json`. It has a section for each platform, with that platform's syscall
  numbers, ioctl commands and its five files to download, and, where the images' kernel records
  were read, its devices, sysctls, mmap protections and flags, named objects and what is not
  read. Where the site covers both platforms, the page also lists the numbers, commands, devices
  opened, sysctls and named objects on both, only on PS4 and only on PS5.
  The index links to the page. Each function page that the summary lists has a **Kernel
  interfaces** card that links to the function's rows on the page;
- **orbis-headers.tar.gz**: the whole `include/` (`--include`'s `orbis/` and `prospero/`, the
  headers, availability.json and the kernel summary of each) and the libc report. The same files give the same bytes on every host: paths
  in order, mtime 0, uid and gid 0, no user names, and gzip with no timestamp.

**Preview in browser**, in Project or the palette, serves the same site from the session, unsaved edits included
([The header and the live preview](header.md)).
