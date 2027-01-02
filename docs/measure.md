# Measuring in a project

`atlas-cli measure` takes one of three forms. The first works anywhere. The other two run in a
project, with the project's directory as the working directory, over the store
(docs/project-file.md).

```sh
atlas-cli measure --image <elf> --library <name> [inputs...]   # one image, every input a flag
atlas-cli measure --library <name> [--platform <p>] [--firmware <fw>] [--out <file> | --stdout] [--check]
atlas-cli measure --all [--out <dir>] [--check]
atlas-cli measure --all --kind reach [--out <dir>] [--check]
```

## `--library`: the inputs, found

`measure --library <name>` finds a library's inputs in `orbatlas.toml` and the store. It then
measures them through the per-image form's own code, so the files it writes are byte for byte the
ones the per-image form writes with those inputs. It prints that per-image command line as `inputs:`
before it starts. By default it writes the library's directory `measured/<platform>/<name>/`, or
`measured/<platform>/firmware/<fw>/<name>/` for a firmware other than the platform's reference
(ps4-abi decision-29 §1, decision-26; [the layout](#the-layout)). A file whose bytes are already
what it gives is left untouched. The rules:

- **The platform** is `--platform`, by default the project's: PS4 where `store.needs` names a PS4
  firmware (or none), else the platform it names a firmware of. Each platform's image is measured
  with its own loader (atlas-image's `Platform`); an image laid out for the other platform among
  the store's (`store.prx` in both the 13.60 and older 7.00 dumps) is named in a note and never
  measured as this one's. A PS5 file carries `image.platform: "ps5"`; a PS4 file carries none
  (absent means PS4).

- **The firmware** is `--firmware`, by default the platform's reference: 11.00 for PS4, and for PS5
  the first PS5 firmware `store.needs` names. The base PS5 firmware is 13.60 (owner, 2026-12-15),
  replacing 7.00, whose older dump stays in the store. `store.needs` must name
  `<platform>/firmware/<fw>` (`ps5/firmware/13.60` for the base), and the store must hold that group.
- **The images looked in** are `<store>/<platform>/firmware/<fw>/system/common/lib`. A library that no image
  there exports is refused, and the refusal names that directory.
- **The image** is the first of these that exports the library:
  1. `<name>.native.sprx`;
  2. `<name>.sprx`;
  3. the only `.native.sprx` that exports it.

  When none does, the image is the one named after the module that the exporting images share.
  libkernel_devtoollog is that case: only libkernel_sys.sprx exports it, so its image is
  libkernel.sprx. Only PS5 has `.native.sprx` files, so PS4's images are what they were
  ([a library's native file](#a-librarys-native-file)).
- **Other images of the library**, among those exporting it with the same module:
  - `<stem>_sys.sprx` is measured as a system image (`--system-image`);
  - `<stem>ForNeoMode.sprx` is measured as a variant (`--other-image`);
  - any other image (libkernel_web.sprx) is named in a note and not measured, as ps4-abi measured
    none.
- **FreeBSD's syscall table** is used for a library of libkernel's module on PS4. It is read at the
  project's `freebsd-11` pin, in the tree `cargo xtask bootstrap` fetches. A project without that pin
  is refused. PS5 carries no syscall table (decision-20): a function whose run reaches a syscall
  says in `not_established.kernel_arity` that the kernel's arity is not established, an argument
  that only reaches a syscall is not counted, and no thin-wrapper verdict or FreeBSD name is given.
  Nothing of PS4's table is borrowed. The older 7.00 dump (owner, 2026-10-11) holds no kernel and
  states no table: its libkernel's stubs pair a syscall number with an exported NID only, with no
  name and no arity, and no image says which FreeBSD it is built on (no ABI tag note, no symbol
  versions; ATL-66.4).
- **A PS5 export that is a syscall stub** records the number it makes at its NID (ATL-68,
  decision-20): `syscall_stub: {nr, method, assumes, task}`, read from the export's first twelve
  bytes, exactly `48 c7 c0 <imm32> 49 89 ca 0f 05` (mov rax, imm32; mov r10, rcx; syscall), `nr`
  the imm32 below 0x80000000. A number only: no name and no arity, and `kernel_arity` stays not
  established. The same reading gives the stubs a function calls (`stub_calls`). A PS4 file
  carries none, so its bytes do not change: its numbers are in `syscalls`, `stub_calls` and the
  thin-wrapper verdict. The header comment, the manual's EVIDENCE and the step card say the
  number.
- **A SELF** is unwrapped to the ELF it holds, as long as the furthest bytes its program headers
  place; it is refused only where they do not account for that length (a gap of a 16 KiB page or
  more before a segment, or more bytes claimed than the file holds), never by its ratio to the
  file (ATL-68: a PS5 title's `right.sprx` rebuilds 66,704 bytes from 12,512).
- **The callers** are the system modules of that directory, named
  `system modules, /system/common/lib, firmware <fw>` (on PS5, `… PS5 firmware <fw>`). A caller
  laid out for the other platform is refused by the sweep and listed as unreadable (ps4-abi
  decision-31). A caller's SDK is read from its process param on PS4 only: the layout read is
  PS4's (libkernel at 11.00), so on PS5 every caller's SDK is `unknown` and the sites of a gated
  function count toward no arm, saying why. PS5's process param holds two words where the SDK may
  lie (+0x10 and +0x14), and PS5's libkernel does not read it: it asks the kernel, by a sysctl, and
  the kernel is not in the dump, so which word is the SDK is not established (ATL-66.4).

`--check` compares the result with the files instead of writing them. `--stdout` writes the one
document the files assemble into.

### A library's native file

atl-107.91. A PS5 firmware has some libraries twice: `<name>.sprx` and `<name>.native.sprx`. PS5's
libSceSysmodule holds two tables of modules. It gives a PS4 program the plain file and a PS5
program the native one, so the native file is the one to measure for PS5. A
store test compares the rule with both tables.

A native file exports its library under one of three names, and the library is always measured under
the name that its image exports:

| native file | library that it exports | measured with |
|---|---|---|
| `libSceAudiodec.native.sprx` | the plain name | `--library libSceAudiodec` |
| `libSceSaveData.native.sprx` | a name of its own | `--library libSceSaveData_native` |
| `libSceMsgDialog.native.sprx` | a name with a dot | `--library libSceMsgDialog.native` |

`measure --library libSceSaveData` still measures the plain file, which some of PS5's own system
programs use. A note then names the native library; nothing else is measured in its place. The code
view of a library that nothing measures follows the same rule. Opening a library by its plain name,
where only its native one is measured, is refused with that name; so is `check` with its old
directory in `measured/`.

The two files of a library have the same function at different addresses, so an address of one is
never looked up in the other. A call site opens the file that it lies in. Where the library's name
opens the other file, the site's function is one of the file itself
(`image:/system/common/lib/libSceAvPlayer.sprx` as the library), which is read only.

### A word only the loader knows

atl-107.79. An image with a thread-local variable of its own carries a pair of words for it: the
number the loader gives the module, which a relocation of type 16 (`R_X86_64_DTPMOD64`) asks for,
and the variable's offset. Code passes the pair's address to `__tls_get_addr`, an import, and gets
the variable's address back. No image says the module's number, so nothing measured may rest on it.
One rule, atlas-image's `loader_words`, for every reader of the image:

- **The image is measured.** The relocation is not applied: the sandbox leaves the file's bytes at
  the word and plants nothing there. `core.json` lists the words in `image.loader_words`; a file
  without it has none. A relocation of any other type that atlas-probe does not apply still refuses
  the image, as does a word whose 8 bytes do not all lie in one segment.
- **A run of an export ends before the instruction that reads the word**, in its own code or in a
  callee's (`ProbeConfig::stop_at_unapplied`), whichever run it is: the ordinary one, a planted
  path's or an SDK arm's. What the run saw before it is kept, `not_established.end` names the
  instruction and the word, and what lies past it is not established. The one way on is the one any
  run that ends inside a callee has (`answered_calls`): the call answered with 0, and said so.
- **An instruction reads the word where any byte it reads is the word's.** The engine has no hook on
  its reads, so the addresses are worked out from the registers before the instruction runs: down
  where a string instruction goes down, outside the operand for a bit string's index, through `fs`,
  and the instruction's own bytes. One whose reads are not known (`xrstor`) ends the run too, and
  names no word. None of this acts in an image whose every relocation was applied.
- **A function that passes the word's address on runs on**, as compiled code does. What comes back
  is the import's, as every import's result is: the run returns the import's placeholder,
  `returns` says `import_value` where it is returned as it came, and a variable reached through it
  is the import's memory, never the image's.
- **A caller** is run on over the file's bytes, and a site is left out where a run its readings
  come from read the word (`caller_relocations`, ps4-abi ABI-95). A caller run for `hints` ends as an
  export's run does. No text an argument points at is read out of the word, in any run.
- **What is read and not run** takes no value from the word: a load is a `load`
  ([the values](#the-values-a-result-takes)), an int-array or a text over it is `writable`, a call site is
  never one of the symbol its entry names, and the C reads the variable at its address, where a
  read-only word would else show as the constant the file has. So does a read that starts before the
  word and reaches into it: the 7 bytes before it are not read-only for the decompiler either. The assembly shows the address.

On the store (2026-12-28, 1,806 images read) type 16 is the only type not applied: 13 images of PS4
11.00, 23 of PS5 13.60, 12 of 7.00 and 10 of the caller corpora, `libSceNet`, `libSceLibcInternal`
and `libSceUlt` among them on both platforms.

## The layout

decision-26. Every platform has a root of its own, PS4's like PS5's, and a library's measurement is
a directory of files, one per kind of fact:

```text
measured/<platform>/<library>/<kind>.json                    the platform's reference firmware
measured/<platform>/firmware/<fw>/<library>/<kind>.json      another firmware
measured/<platform>/callers/<corpus>/<library>/<kind>.json   a caller corpus beyond the system modules
measured/<platform>/hardware/<library>.json                  a console's runs on that platform
measured/<platform>/images/<image>/kernel.json               an image no library's kernel record is of
measured/<platform>/<library>/identity.json                  the same code across images (decision-31)
measured/<platform>/images/<image>/identity.json             the same, of an image no library reads
measured/<platform>/identity/classes.json                    the classes of the same code, each once
measured/<platform>/<library>/reach.json                     what the code reaches through each argument
```

`images/` and `identity/` hold no library ([below](#the-images-no-library-reads),
[and](#the-same-code-across-images)): a directory of them has no `core.json`, so no reader of
libraries lists it.

A library's kinds (atlas-format's `layout::LIBRARY_KINDS`), each file named after its kind:

| kind | what it holds |
|---|---|
| `core` | the image, the tools, pins and reproduce commands, the objects, the other images, the caller corpus's relocations, and every function's record but what the kinds below take: its arity, parameters, widths, returns, variadic verdict, uses, flows, syscalls, wrappers, assumptions and `callers[]` |
| `values` | the values a result takes (ATL-86): each function's `returned_values` (and `not_established.returned_values`), `result_compares`, and each caller's `result_compared`, by the caller's id in the order `core` lists them |
| `gates` | each function's `sdk_gates` |
| `globals` | the image's `globals` |
| `kernel` | the image's kernel interfaces, `kernel` (ATL-88 stage 2, [below](#the-kernel-interfaces-an-image-uses)) |
| `structures` | the layouts, `structures` |

A corpus's kinds (`layout::CORPUS_KINDS`) are `core`, `values` and `structures`, cut the same way.
A new kind is a name in the list and its parts in `layout::split`, as `kernel` was added (ATL-88
stage 2). Every kind's file is written, an empty one too, so each carries the digest it was
made at.

An image whose code accesses none of its writable data has a `globals.json` with a digest and no
`globals` key: the scan runs over every image, and records nothing where it found nothing. The
digest tells it from a scan that did not run, and a reader of the data takes it as a scan with no
access (atl-107.83). Such a file also leaves out the functions the scan could not decode.

Each file is an envelope (`schema` `orbatlas/2`, or `orbatlas-callers/2` for a corpus; `kind`;
`library`; `digest`; `methods`) around its part of the document. **`methods`** writes each `method`,
`assumes` and `arms_method` text of the file once, by an id (the first 12 hex digits of the text's
sha256), and every record names the text by that id (decision-26 §4). atlas-format's `layout`
assembles a directory's files back into the one document every reader reads, the model the ingest
makes in memory (`orbatlas/1`, `orbatlas-callers/1`), the texts written back in place and the
orbatlas tool's `revision` the files' digests together; a file that does not belong (another
library's, another layout's schema, a function or a caller its `core.json` does not hold, an id its
table lacks, an entry nothing names) is refused, never read hopefully. It is the one loader: the
validator, the checker, the generator, the site, the app, the CLI and the tests all read through it.

### A digest per kind

`crates/atlas-measure/build.rs` cuts the measuring code into **groups** (`GROUPS`): `base`, what
every fact is made by (atlas-probe and atlas-image, the ingest that loops over the exports, the
format the files are written in), and a group per part only some kinds come from: `sweep` (the
caller sweep), `walk` (atlas-probe's reading of the values a result takes), `callers`, `gates`,
`core`, `globals`, `kernel`, `structures`, `values`, `corpus`, `identity` and `reach`. Each kind (`KINDS`) is made from the groups it
lists; a corpus's kinds also read the callee's `core` and `gates` files, and the reach kind the
`core` files of the libraries it imports from:

| kind | made from | reads |
|---|---|---|
| `core` | base, sweep, callers, gates, core | |
| `gates` | base, core, gates | |
| `globals` | base, globals | |
| `kernel` | base, core, kernel | |
| `structures` | base, sweep, callers, gates, core, globals, structures | |
| `values` | base, sweep, walk, callers, gates, values | |
| `callers/core` | base, sweep, callers, gates, core, corpus | core, gates |
| `callers/structures` | base, sweep, callers, gates, core, structures, corpus | core, gates |
| `callers/values` | base, sweep, walk, callers, gates, values, corpus | core, gates |
| `identity` | base, walk, kernel, identity | |
| `reach` | base, reach | core |

The identity kind lists `walk` and `kernel` because a body's one jump is read by the walk's flow
(atlas-probe's `values/form`) and its strings by atlas-image's one reader of them (`strings`, the
kernel group's): an edit of either moves the identity kind's digest too.

A kind's digest is that of its groups and of the kinds it reads. A change to one group's code
moves only the digests of the kinds made from it: an edit of `ingest/values.rs` makes `values` and
`callers/values` stale and nothing else. A module is a group's own only where what it computes ends
up in the kinds that list the group and in no other's; one whose output reaches every kind is `base`'s.
tests/measuring_sources.rs derives the reached modules from the code and holds the groups to them,
each module in one group; another test holds that an edit of one group's code moves only the
digests of the kinds made from it. pins.toml's `[measuring]` pins each kind's digest; a project's
`orbatlas.measuring_digest` is all of them together.

## The kernel interfaces an image uses

ATL-88 stage 2. A library's `kernel.json` holds its image's `kernel` record, read from the image
alone, nothing run (`crates/atlas-measure/src/kernel.rs`): what an open kernel must give the
system libraries, as numbers, addresses and NIDs. Unlike a function's record it covers every
function of the image, exported or not. Its function starts are every `.eh_frame` start, with its
extent, and every function export's address that `.eh_frame` does not list, with its `st_size`.
`image` and `sha256` name the image read: for a library measured from another of its images (one
only a system image exports), that image, which `core.json`'s `image` does not name. Two libraries
of one image have the same record.

```json
"kernel": {
  "image": "libSceTiny.sprx", "sha256": "<64 hex>",
  "stubs": {"method": "…", "assumes": "…", "task": "ATL-88.10",
    "found": [{"address": "0x1230", "nids": ["BBBBBBBBBBB"], "nr": 54},
              {"address": "0x1250", "nr": 4}]},
  "stub_calls": {"method": "…", "assumes": "…", "task": "ATL-88.10",
    "functions": [{"function": "0x2000", "nids": ["AAAAAAAAAAA"],
      "calls": [{"at": "0x2014", "stub": "0x1230", "nr": 54, "unchanged": ["rdi", "rsi"]}]}],
    "not_read": [{"function": "0x3000", "reason": "backward-branch"}]},
  "imports": {"method": "…", "assumes": "…", "task": "ATL-88.11",
    "found": [{"nid": "CCCCCCCCCCC", "library": "libkernel", "module": "libkernel",
               "call": 12, "tail": 0, "indirect": 1, "ref": 0}]}
}
```

(Every value invented.)

- **`stubs.found`**: each function start whose first twelve bytes are a syscall stub, as an
  export's `syscall_stub` is read (`mov rax, imm32; mov r10, rcx; syscall`, the number below
  `0x80000000`), sorted by address; `nids` are the function exports at that address, of every
  library of the image, and absent for a stub no export names. PS4 and PS5 alike.
- **`stub_calls`**: each function, over its extent, read as an export's `stub_calls` are: every
  direct call of a stub in the same image, with the argument registers that reach it unchanged
  (`rdi rsi rdx rcx r8 r9`, in that order). `functions` lists those with at least one such call;
  `not_read` lists those the reading refuses, with the first of its rules each fails: `no-size`,
  `undecodable`, `backward-branch` (a loop), `indirect-jump` (a jump table). A function in
  neither list was read and calls no stub of its own image.
- **`imports.found`**: every import of the image with its call sites counted by class, as
  atlas-image's call sites find them in a linear decode: `call` (a call of its PLT entry), `tail`
  (a jump to it), `indirect` (through its GOT slot or a data word), `ref` (any other reference),
  sorted by (`library`, `nid`); an import no site names is listed with zeros. A call of another
  image's stub is a site here; which number it reaches is a fact of the exporting image's own
  `stubs`, joined at generation (the kernel summary, `docs/kernel-summary-schema.md`).

The validator (atlas-format's `validate::check_kernel`) holds the record to these rules.

### What is passed at a watched call

ATL-88 stage 3 (decision-27, decision-28). The record's `calls` holds what the image passes at
each call of a function of the **watched table** (`crates/atlas-measure/src/kernel/watched.rs`,
written by hand, decision-27 D6): `open`, `_open`, `openat`, `ioctl`, `sysctl`, `sysctlbyname`,
`sysctlnametomib`, `mmap`, `mprotect`, `shm_open`, `shm_unlink`, `sem_open`, `sem_unlink` and
`socket`, each with the positions its FreeBSD 11 manual page gives (at the pinned `freebsd-11`
commit, a test holding each to the page's synopsis); and thirteen `sceKernel*`/`scePthread*`
functions, whose six argument registers are each read as whatever they hold (`any`), so no
prototype nobody measured is written here. On PS5 the libc rows' positions are FreeBSD's as
expected, not established, and its `assumes` says so (decision-27 point 9).

```json
"calls": {"method": "…", "assumes": "…", "task": "ATL-88.23",
  "found": [
    {"at": "0x3024", "class": "call", "function": "0x3000",
     "callee": {"name": "ioctl", "nid": "DDDDDDDDDDD", "library": "libkernel"}, "paths": 2,
     "arguments": [
       {"position": 0, "reading": "from-call",
        "values": [{"value": "0xffffffff", "bits": 32, "paths": 1},
                   {"from_call": {"at": "0x300d", "nid": "EEEEEEEEEEE", "library": "libkernel",
                                  "name": "open"}, "paths": 1}],
        "not_established": []},
       {"position": 1, "reading": "ioctl-command",
        "values": [{"value": "0xc0084401", "bits": 32, "paths": 2,
                    "decoded": {"direction": "in_out", "size": 8, "group": "0x44", "number": 1}}],
        "not_established": []}]}],
  "not_read": [
    {"at": "0x4100", "function": "0x4000", "nids": ["AAAAAAAAAAA"],
     "callee": {"name": "open", "nid": "EEEEEEEEEEE", "library": "libkernel"},
     "reason": "too-many-states", "limit": 512},
    {"at": "0x4200", "function": "0x41e0",
     "callee": {"name": "open", "nid": "EEEEEEEEEEE", "library": "libkernel"},
     "reason": "indirect-jump", "about": "0x41f0"}]}
```

(Every value invented.)

- **The sites**: every site atlas-image's call sites find of a watched import, of class `call`,
  `tail` or `indirect` (a `ref` takes an address and calls nothing: `imports` counts it), and
  every direct call or tail jump of the image's own export of a watched function (libkernel
  calls its own `open`). `callee` names the row, the NID and the library; `function` is the
  start of the `.eh_frame` function holding the site.
- **The paths**: the function is decoded linearly over its extent; every path from its first
  instruction to the site, following fall-through, both ways of a conditional branch and direct
  jumps inside it, never going back (a loop is not gone around). `paths` is how many. Each path
  is evaluated from the function's entry (atlas-probe's `values::held`): constants, image and
  frame addresses, call results, and what the path stored in the frame's slots. The paths are
  not enumerated one by one (decision-30, superseding decision-27 D8): the function is walked
  once in address order, every edge going forward, and at each instruction that leads to the
  site the distinct states it is reached in are kept, each with how many paths give it; paths
  that reach an instruction in equal states go on as one (atlas-probe's `paths::states_to`).
  What reaches the site is what each path would have evaluated to, grouped, so the values and
  their path counts are those of the enumeration wherever it ran (a store test holds the two
  equal at every site the enumeration of at most 64 paths read). More than 512 distinct states
  at one instruction refuses the site; `paths` itself has no bound but a count's (`u64`).
  ⚠ A count is written as a JSON integer and can pass 2^53 (the store holds sites near 10^16):
  a reader that parses JSON numbers as doubles, JavaScript's `JSON.parse` among them, rounds
  it. Read `paths` as a 64-bit unsigned integer.
- **The readings**, one per listed position, of the register System V passes it in (rdi, rsi,
  rdx, rcx, r8, r9), just before the site:

  | reading | value | its keys |
  |---|---|---|
  | `integer` | a constant at the row's width | `value` (`0x` hex), `bits` |
  | `ioctl-command` | a constant's low 32 bits, decoded by ioccom.h where it decodes | `value`, `bits` 32, `decoded` |
  | `string` | the NUL-ended printable text the pointer points at, in a segment that is not writable | `string`, `address` |
  | `int-array` | the entries the pointer points at, their count the constant of another position (at most 32): on the stack, each stored on the path, a wider store covering whole entries split little-endian (decision-27 D9); or in read-only data | `array`, `width`, `where` (`stack`, `image`), `address` (`image` only) |
  | `from-call` | which call's result it is: an import's (`nid`, `library`, `name` where it is watched), an address of the image (`target`), or a call through a register (`indirect: true`); a constant there is that constant, mmap's fd -1 (decision-27 D10) | `from_call` {`at`, …}, or `value`, `bits` |
  | `any` | any of the above (an integer at 64 bits), or `address` alone for an image address where no string reads | |

  Each value once, with how many paths give it; each reason likewise, in `not_established`; the
  two sum to the site's `paths`. Both lists are sorted (atlas-format's `schema::order`).
- **The reasons** a position is not established, each with what it is about (`about`) where it
  has one:

  | reason | meaning | `about` |
  |---|---|---|
  | `entry` | what the function was entered with: an argument passed on | — |
  | `call` | a call on the path overwrote the register | the call |
  | `call-result` | a call's result where the reading is not `from-call` | the call |
  | `load` | read from memory the path does not follow (anything but the frame) | the load |
  | `computed` | computed from what is not known, or an address cut to fewer bits | the instruction |
  | `other` | written by an instruction the evaluation does not follow | the instruction |
  | `frame-lost` | rsp was moved so that the frame is not known | the instruction |
  | `stack` | a pointer into the function's frame where a string is read (built at run time) | the instruction that made it |
  | `writable` | the pointer is into a writable segment, or an int-array or a text runs into [a word only the loader knows](#a-word-only-the-loader-knows) | the address |
  | `not-a-string` | the bytes there are not printable ASCII ended by NUL within 256 | the address |
  | `outside-image` | the address lies in no segment, or past its file bytes | the address |
  | `null`, `not-a-pointer` | a pointer position holds 0, or another constant | — |
  | `count-not-constant`, `count-too-large` | an int-array's count is no constant, or over 32 (`count`) | — |
  | `entry-not-stored` | an int-array's entry `index` was not stored on the path, or only in part; an array a vector store copied from a constant pool reads so (decision-28 point 10) | — |
  | `an-address` | an image or frame address where an integer or a call's result is expected (decision-28 point 5) | the image address |

  An int-array's entry not read gives its reason with its `index`. A register's load of part of
  a wider slot stays `load` (decision-28 point 12).
- **Not read** (`not_read`, a whole site): `no-function` (no `.eh_frame` function holds it),
  `undecodable` (a byte of the function does not decode, `about` it), `indirect-jump` (the
  function has an indirect jump, `about` the first, so no set of paths is every path, decision-27
  D7; a `jmp` through an import's GOT slot or a data word its relocation fills is a tail call,
  which leaves the function as a jump to a PLT entry does, and no indirect jump, decision-29
  point 2; one through a register or a computed table is), `too-many-states` (more than
  `limit`, 512, distinct states reach one instruction on the way to it, decision-30),
  `too-many-paths` (more paths than a count holds, `limit` 18446744073709551615), `unreached`
  (no path from the entry reaches it). Each names the start of the function holding it
  (`function`) and that function's exports' `nids`, as `found` does, but a `no-function` one
  (ATL-97). The summary counts them and lists each (docs/kernel-summary-schema.md).
- **What it assumes** (the section's `assumes`): the code is the function's and is entered at its
  start; each path is a way the code can go, which one is taken is not known, so a value is a
  path's and not a run's (a call that does not return is followed past); an `int n` other than
  `int 3` returns to the next instruction, and `int3`, `ud2` and `hlt` end a path (ATL-98); a call
  returns, writes rax, may change every other caller-saved register, keeps rbx, rbp, rsp and
  r12–r15, and may write any frame slot once the frame's address was given to a call or stored;
  memory other than the frame is not followed; a site in data the linear decode read as code may
  be listed.

### Inline syscalls

The record's `syscalls` (ATL-88.24) lists every `syscall` instruction of every function start
(the starts `stubs` reads, each over its extent) that is not a stub's own (the third instruction
of a start `stubs.found` lists, at its address + 10: `stubs` says it). Its number is rax, read at
64 bits on every path from the function's entry, as `calls` reads a position:

```json
"syscalls": {"method": "…", "assumes": "…", "task": "ATL-88.24",
  "found": [{"at": "0x5010", "function": "0x5000", "paths": 2,
             "values": [{"nr": 4, "paths": 1}],
             "not_established": [{"reason": "load", "about": "0x5008", "paths": 1}]}],
  "not_read": []}
```

A constant below `0x80000000` is the number (`nr`); a constant at or above it is
`not-a-number` (decision-28 point 6: `mov rax, imm32` sign-extends such an immediate, so rax is
negative), about the instruction that wrote rax; a call's result or an address is `computed`;
anything else the register reasons of `calls`. `not_read` holds a syscall whose function, or
paths, `calls` would refuse, with the same reasons and its `function`. Only the number: which
syscall it is and what it is given are not measured here (decision-20). The summary joins the
numbers as `inline`.

### Strings with a listed prefix

The record's `strings` (ATL-88.25, decision-27 D5) lists every string of the image that starts
with a listed prefix, `/dev/` only, with what refers to it, so a path that reaches open through a
table, or one no watched call is seen to open, is still listed:

```json
"strings": {"method": "…", "assumes": "…", "task": "ATL-88.25", "prefixes": ["/dev/"],
  "found": [{"address": "0x8000", "text": "/dev/tinydev0",
             "refs": [{"at": "0x2004", "kind": "code"}, {"at": "0x9010", "kind": "data"}]},
            {"address": "0x8010", "text": "/dev/tinydev1", "refs": []}]}
```

- **A string** is 1 to 256 bytes of printable ASCII and a NUL inside the file bytes of a segment
  that is not writable (atlas-image's `strings`); one in a writable segment may change at run
  time and is not listed (its open reads `writable`). Each is listed where it starts: after a NUL,
  or after any byte that is no text. One that starts inside another string (a tail the linker
  merged: `"/dev/x"` inside `"y/dev/x"`) is listed only where something refers to its address
  (decision-28 point 11).
- **`refs`**: each instruction whose rip-relative operand is its address (`code`, a reference
  atlas-image's call sites find in their linear decode), and each data word an
  `R_X86_64_RELATIVE` relocation fills with it (`data`), sorted by `at`. A string nothing refers
  to is listed with `refs: []`, never dropped.

### The images no library reads

Owner, 2026-10-18. Every image of the platform's reference firmware in the store, below any
directory of it (`system/common/lib`, `system/priv/lib`, `system_ex/…`), whose kernel record no
library's `kernel.json` holds, has its record in `measured/<platform>/images/<image>/kernel.json`,
with no `core.json`. That is every image but those the measured libraries' records name: a
library's system image or variant (`libkernel_sys.sprx`, `<stem>ForNeoMode.sprx`) has one too,
since its library's record is of the image the library is measured from.

- **The record** is a library's, made by the same code (`atlas_measure::kernel::image_file`, then
  `kernel::record`) at the same digest, the `kernel` kind's: the image is read, nothing is run, so
  its relocations are not held to what a run needs.
- **The file** is a library's `kernel.json` as the library writer writes it (its `methods` table,
  its `digest`, its `kind`), with two keys of its envelope changed: `schema` is `orbatlas-image/2`,
  and `image`, the directory's name, stands where a library's file names its `library`.
  atlas-format's `image_kernel` writes it and reads it back through the library loader, into
  `{schema: "orbatlas-image/1", image, kernel}`; the validator's `check_image` holds it, its
  record as `check_kernel` holds a library's.
- **The directory** is the image's file name. Where two images of the firmware share a file name,
  each is named by its path below the firmware's directory, every `/` written as `+`
  (`system+priv+lib+libSceFoo.sprx`); its record still names the file.
- **What has none**: a file of the firmware that does not read as a Sony image (the dump's copy
  keeps it as it was) and an image laid out for the other platform (`store.prx` in the 13.60 and
  older 7.00 dumps, ps4-abi decision-29 §6b) are each named in a note. Only the reference firmware's
  root has `images/`.
- **Regeneration** is as for any other file: `measure --all` produces every image's file through
  the same code as `--check`, compares its bytes, and writes it only if they differ. Equal files
  keep their bytes and mtimes. With `--check` each is compared, a stale digest said so. A file of
  `images/` that no image of the store gives is reported, never removed. Where a library failed,
  its record's image is not known, so no image's file is made in that run and those there are kept.

Measured on the owner's store when `images/` was first regenerated (2026-10-18): 391 images for
PS4 11.00 (58 MB, libSceNKWebKit's the largest at 7.8 MB) and 514 for PS5 7.00 (65 MB), every file
of the two firmwares but the 22 libraries' images per platform and PS5's `store.prx`. Only
`libkernel_web.sprx` holds stubs of its own (297 and 327); every other image reaches the kernel
through its imports, which the summary joins. The run took 65 seconds with the sweep's cache warm;
reading every function of an image takes no copy of the rest of its segment, so a 60 MB image is
read in seconds.

Measured on the owner's store when stage 2 was regenerated (2026-10-18): 22 files per platform,
0.95 MB for PS4 11.00 and 1.19 MB for PS5 7.00 (libkernel's the largest, about 0.3 MB), 683 and
769 stubs, 904 and 1229 functions with stub calls, 3049 and 3832 functions not read, 1071 and 1332
imports. The scan is a linear read of the image within each library's ingest; that regeneration
rewrote every file of measured/ (the kind's introduction moved every digest, and each other file
changed in its digest line alone) in 70 minutes with a cold sweep cache, and again in 51 seconds
with the sweep's cache warm.

Measured on the owner's store when stage 3 was regenerated (2026-10-18): the libraries' 22
`kernel.json` per platform hold 2.39 MB for PS4 11.00 and 3.39 MB for PS5 7.00, the `images/`
files 64 MB (391 images) and 75 MB (514). Over the 413 and 536 distinct images' records, 2925 and
5348 watched sites are read; 248 and 346 are not (indirect-jump 127 and 161, too-many-paths 97 and
138, unreached 24 and 47); 3 inline syscalls each are read and 14 each not read (indirect-jump).
Reading the calls adds tens of milliseconds to a library's record (libkernel's: about 20 ms) and
about a second to the largest image's (libSceNKWebKit). The regeneration rewrote every file of
measured/ (atlas-image's `lib.rs` is `base`'s: every digest moved), 1364 files, in 72 minutes with a
cold sweep cache. Decision-29 point 2 (a `jmp` through an import's slot is a tail call) moved the `kernel` digest
alone: `measure --all` then rewrote the 949 kernel files and kept every other file byte for byte,
in 48 seconds. Every indirect jump the scan found in the libraries is through a register (a jump
table or a computed target), so no site came back.
Decision-30 (the paths merged by equal states, at most 512 distinct states at an instruction) and
ATL-97 (each site not read names its function) moved the `kernel` digest alone: `measure --all`
rewrote the 949 kernel files in 30 minutes (the caller sweep's cache, keyed by atlas-probe's
sources, was cold) and kept every other file byte for byte. Every site refused as too-many-paths
before is read: 3022 watched sites read on PS4 and 5468 on PS5 (2925 and 5330 before), 151 and
206 not (indirect-jump 127 and 159, unreached 24 and 47), none too-many-states; the most paths to
one site are 9983464078049280 (PS5).
ATL-98 (an `int n` other than `int 3` goes on to the next instruction) and ATL-96 (the value walk
on the same rule) moved the `kernel`, `values` and `callers/values` digests: `measure --all`
rewrote their 1056 files in 72 minutes (the caller sweep's cache cold) and kept every other file
byte for byte. No site read or refused changed (3022 and 5468 read, unreached 24 and 47): the
calls' and syscalls' `assumes` say the rule, and every `values.json` changed in its digest line
alone. Over the measured images, `int 41h` and `int 44h` occur on PS4 11.00 (3793 and 510) and
`int 41h`, `43h`, `44h` and `45h` on PS5 7.00 (4805, 3, 3 and 401).

## The same code across images

decision-31 (layout (e), ATL-100.5). The `identity` kind records which functions of the platform's
firmware have the same instructions: relations between functions, never a fingerprint (no body's
digest is written). Its model and validator are atlas-format's `identity` and
`validate::check_identity`, `check_classes` and `check_identity_files`; atlas-measure's
`identity::file::platform` makes a platform's files, and `measure --all` writes them
([below](#--all-measured-regenerated)). It is not one of `layout::LIBRARY_KINDS`: a library's
directory reads the same with or without its `identity.json`.

```text
measured/<platform>/identity/classes.json            every class of the same code, each once
measured/<platform>/<library>/identity.json          a library's image (its kernel.json's)
measured/<platform>/images/<image>/identity.json     an image no library reads (decision-28)
```

Every image of the platform's reference firmware in the store is read, each under its directory's
name (decision-28 point 1, one each); an image laid out for the other platform and a file that is
no Sony image are noted and read into no class. Each file is a kind's file as the library writer
writes it (`schema` `orbatlas/2`, `kind` `identity`, `digest`, `methods`), naming its `library`; an
image's names its `image` and its `schema` is `orbatlas-image/2`; the class file names its
`platform`. An image's and a library's file read back, through the library loader, into
`{schema: "orbatlas-identity/1", library | image, identity}`; the class file into
`{schema: "orbatlas-identity-classes/1", platform, identity}`.

**A class** is the functions of one masked shape (the same instructions), at or above the floor,
two or more of them, one an export. The class file:

```json
"identity": {
  "platform": "ps4", "firmware": "11.00", "method": "…", "assumes": "…", "task": "ATL-100.5",
  "counts": {"images": 3, "classes": 1, "members": 4},
  "classes": [
    {"id": 0,
     "first": {"image": "libSceTiny.sprx", "at": "0x6150", "nids": ["AAAAAAAAAAA"]},
     "identical": [{"image": "libSceTiny.sprx", "at": "0x6360"}],
     "same-references": [{"image": "libSceOther.sprx", "at": "0x2000"}],
     "same-instructions": [{"image": "libSceUpper.sprx", "at": "0x3000", "nids": ["CCCCCCCCCCC"]}],
     "nid_sets": 2}
  ]
}
```

- **`first`** is the export that comes first by image and address among the class's exports: the
  known function the others are of. Every other member is listed once, at its level **against the
  first**, each level's members by image and address, a level with none not written. `nids` are the
  NIDs exported at a member, sorted, not written for an unexported one.
- The classes ascend by their first member, and a class's **`id`** is its place among them.
- **`nid_sets`** is how many distinct NID sets the members are exported under: more than one is an
  ambiguous match, said so, never chosen between.
- `counts`: the images read, the classes, and their members (the first ones with them).

**An image's file** (a library's the same, naming its `library`):

```json
"identity": {
  "image": "libSceOther.sprx", "sha256": "…", "method": "…", "assumes": "…", "task": "ATL-100.5",
  "counts": {"functions": 10, "read": 9, "invalid": 1, "short": 4,
             "short_by_length": {"0-7": 2, "8-15": 1, "16-31": 1, "32-63": 0, "64-127": 0,
                                 "128-255": 0, "256-1023": 0, "1024-": 0},
             "no_extent_exports": 0, "listed": 2},
  "functions": [
    {"start": "0x2000", "end": "0x21e8", "instructions": 131, "exported": [], "class": 0,
     "level": "same-references",
     "differs": [{"offset": "0x5c", "here": {"function": "0x7000"},
                  "there": {"function": "0x7100"}}]},
    {"start": "0x13c70", "end": "0x13c75", "instructions": 1, "exported": ["BBBBBBBBBBB"],
     "jump_only": {"function": "0x31b40"}}
  ]
}
```

- **`counts`**: `functions` is every `.eh_frame` extent but the PLT, `read` those decoded whole and
  `invalid` those that hit an invalid instruction (`read + invalid = functions`); `short` those read
  under the floor, 16 bytes and 4 instructions (`identity::MIN_BYTES`, `MIN_INSTRUCTIONS`), counted
  by length in every bucket of `short_by_length`, never in a class; `no_extent_exports` the
  function exports `.eh_frame` gives no extent; `listed` the length of `functions`.
- **`functions`** ascend by `start`, each once. A function is listed when it is in a class
  (`class`, the class's id) or is one jump (`jump_only`, whatever its length); one with neither is
  not. `exported` are the NIDs its image exports at its start, sorted.
- **`level`** and **`differs`** are written only where the function is not identical to its
  class's first member (and never for the first itself): `same-references` (every import and export
  named the same), `differs` the positions not shown the same, none an import or an export;
  `same-instructions`, `differs` naming at least one import or export that differs. A difference is
  at an offset inside the function, ascending; `here` is this function's target, `there` the first
  member's; its sides never name the same import or exports of the same NIDs. Differences between
  two other members are not written: a reader derives them when it needs them.
- **A target** (`jump_only`, a difference's `here` and `there`) is one of `{"import": {"nid",
  "library"?}}`, `{"export": {"nids", "address"}}` (an export of the same image, every NID at the
  address), `{"function": "0x…"}` (a start nothing exports), `{"string": "0x…"}` (a read-only
  string: compared by content in memory, only its address written) and `{"data": "0x…"}`. A jump
  goes to a function, an export or an import.
- **The levels**: `identical` when every outside reference names the same thing (the same address
  in one image; across images the same import, an export of the same NIDs, a string of the same
  text, an unexported function of one settled class; a global of another image never does);
  `same-references`; `same-instructions`.
- No value of 64 hex digits but `sha256` (and the envelope's `digest`): a planted fingerprint is
  refused.

**The files of a platform are held to one another** (`validate::check_identity_files`, and
`check_identity_root` over a root): every class a function names is in the class file and holds the
function at the level it says (as its first member where it says none and is the first); every
member of a class is listed by its own image's file at its address, in that class, at the level the
class says, exported under the NIDs the class says; a member is in one class; two files of one
image (two libraries measured from it) hold the same record.

`atlas-cli identity [--measured <dir>] [--platform <p>]` lists the classes, a line each;
`--library <name>` or `--image <dir>` a library's or an image's functions with their class, level
and differences; `--class <id>` a class's members by level. It reads only, the files held to one
another first.

On the owner's store (2026-10-19): PS4 11.00, 413 images (a file each, 22 of them libraries'; 5,351
classes of 35,919 members), 28.3 MB of image files and a 4.6 MB class file as written (13.6 MB and
2.4 MB as compact JSON); PS5 7.00, 536 images (5,932 classes of 29,315 members), 25.7 MB and
4.1 MB (12.3 MB and 2.1 MB compact). Made in about 2.4 s per platform (release, 12 threads), peak
memory about 2.4 GB.

## What the code reaches through each argument

atl-107.87. A run records the accesses of the one path it takes. The `reach` kind reads the code
instead and runs nothing: for each function a library exports from the image it is measured from, at
the platform's reference firmware, every access through each of its six register arguments, in the
function and in the functions it calls. atlas-measure's `reach` is the reading, atlas-format's
`reach` its model and `validate::check_reach_file` its rules. It is not one of
`layout::LIBRARY_KINDS`: a library's directory reads the same with or without its `reach.json`, and
a reader takes a missing one as no reading. `validate` on the directory holds the file too.

```text
measured/<platform>/<library>/reach.json
```

The file is a kind's file as the library writer writes it (`schema` `orbatlas/2`, `kind` `reach`,
`library`, `digest`, `methods`) and reads back into `{schema: "orbatlas-reach/1", library, reach}`.
Its record names the `image` and its `sha256`, the `method`, what it `assumes` and the `task`, and
holds:

- **`counts`**: `exports`, the addresses the library exports a function at; `read`, those
  `.eh_frame` gives an extent; `no_extent`, the rest, not read.
- **`ceilings`**, by library and NID: the most argument registers an import takes, for each import a
  call was held to one ([below](#how-many-registers-an-import-takes)), and 0 for `__stack_chk_fail`.
- **`functions`**, by `address`, with the `nids` exported there and their **`arguments`**, each one an
  access was found through, or a read of the library's own copy. Of an argument that is not listed the
  file says nothing: it may be unused, handed on or lost, or its function not read. A function with
  none to list is left out.
- **`accesses`** of an argument, by `offset` from the pointer the caller passes (negative below it):
  the `width`, whether it is a `read` or a `write` (an instruction that does both is two), the
  instruction (`at`), the start of the `function` that holds it, and the calls `through` which the
  export gets there, in order; an access of the export itself has none.
  - **`steps`**: the access is at `offset` and any multiple of one of these, an element of an array
    whose index is not known. At most four, none a multiple of another. Without `steps` the offset
    is exact.
  - **`fill`**: a write of more than one byte whose every byte is this one, on every way to it. The
    reading says no other value.
- **`handed`**: the pointer, or an address counted from it, in a parameter register at a call of an
  import that may take that register, with the `offset`, the import's NID and library and the
  register's place. It is a note and no evidence of a field: the code does not say whether the
  import has that parameter, nor what it does there.
- **`copies`**: what is copied of the argument (`access` `read`), or to it (`write`), as the bytes of
  one object: the first `offset`, how many `bytes`, the instructions (`at`), their `function` and the
  calls `through`. It repeats no access; it says which of them belong together. Three things are a
  copy (`by`):
  - `moves`: loads whose values are stored unchanged, each piece as far from its place in the copy as
    the next, in one straight run of code with no jump and no call in it. The pieces leave no gap, and
    at least one is wider than 8 bytes, which no field is: fields moved one after the other are no
    copy. A run with a gap between two pieces is none in any part. `at` has the argument's own
    instruction of each piece, by offset. A copy of an element of an array has the **`steps`** its
    accesses have (atl-107.100): it starts at `offset` and any multiple of one of these. Its pieces
    are those whose address is made of the same registers, unchanged between them; a piece whose
    address is computed in another register is missed, and stays an access like any other.
  - `string`: a string instruction that moves more than one element, a constant number of times.
  - `import`: a call of `memcpy` or `memmove` for a constant number of bytes. The pointer is `handed`
    there, and no access is known of it.

  A copy is at least as long as the code shows. It may be of the first part of a larger object, such
  as an array it starts with, which is why a copy of one piece in particular is weak evidence of a
  size.
- **`lengths`** (atl-107.95): each constant number the code hands on together with the pointer, or
  with an address counted from it (`offset`): the function stores `{pointer, number}` in its own frame
  and gives the pair's address to a call in register `parameter`, or 0 in its place on another way.
  Listed are the number (`bytes`), the call (`at`), its `function` and the calls `through`, and the
  instructions that `set` the number, with the address of the image's constant `data` it is read from
  where it is no immediate.

  ⚠ What the number means the code does not say, nor that it belongs to the pointer at all. It is
  nearly always the length of a buffer that goes to another process. It may be a count, a command, or
  another local that only lies behind the pointer on the stack: `void *p = a; uint64_t flag = 7;
  out(&p); use(&flag);` can leave the same code as a pair. So it is no evidence of a size until
  somebody's reading, cited, says that it is the length
  ([names-schema.md](names-schema.md#where-a-field-begins-and-what-the-code-was-read-doing-atl-10787)).
  A number in an argument register beside the pointer is not listed at all: it is mostly an operation
  code, a flag, or the size of something else beside a pointer that is only left over in its register.
  Only a pair with the pointer first is found, at the very address the call is given: one that a larger
  object or an array of pairs begins with is found, one further inside it is not. All 8 bytes of the
  number are constant on every way to the call, and it is from 1 to 16 MiB; a store that may cover the
  pair, or a call that was given an address at or below it, ends it. A function with `std` in it has
  none listed.

  ⚠ A limit: which argument registers a call takes is known only of an import with a ceiling
  ([below](#how-many-registers-an-import-takes)). At any other call all six count, so a pair whose
  address is only left over in one of them is listed as if that call were given it.
- **`own_copy`** (atl-107.99): what the library reads of its own copy of the argument's bytes. A
  library often copies the structure it is handed, to its frame or into an object of its own, and reads
  the fields there. Each entry has the `offset` the bytes had in the argument, the `width` (1 to 8
  bytes; a wider read is none of a field), the read (`at`), its `function` and the calls `through`, and
  the instructions that made the copy (`copied`): each load and each store, or the string instruction
  or call that moved it. It is no access through the pointer and is listed apart from them.

  A read is listed where on every way to it the address is this place of the argument or of its copy,
  and nothing wrote those bytes since they were copied ([below](#the-librarys-own-copy)). One that
  writes the value back is none, and neither is a piece of a further copy.
- **`lost`**: what was done with the pointer and not followed, in one word each:

| word | the pointer |
|---|---|
| `indirect-call` | was given to a call through a register or memory |
| `indirect-jump` | was alive in a function at a jump whose targets the code does not name, or at a return that is one: the stack pointer is not where it was at the entry, or the return address was written |
| `instruction` | was taken by an instruction the reading has no rule for, or was alive where string instructions are made to run downwards |
| `recursion` | was given to a function on the way to its own call |
| `repeat` | was given to a string instruction with no constant count, or one of no known width |
| `stack` | was in a stack slot that a function called reads as its own argument, or that was written for a call of code not read; or in one whose place is no longer known |
| `stored` | was written to memory that is no stack slot of the function's own, or put in a vector |
| `system-call` | was in an argument register at a system call |
| `unknown-index` | was moved by an amount nothing bounds, and then used |
| `unknown-pointer` | was used through a value made from it in a way not followed, such as one of two objects |
| `unread-code` | was alive at a jump to code no function's extent holds, or to a part of the function that has an extent of its own |

An argument with neither `lost` nor `handed` was followed completely (`Argument::is_whole`): every use
of the pointer is one of its accesses, or none (a comparison, a cache hint, an address made and not
used). How far they reach is known only where none has `steps`.

**That it was followed is shown, not presumed.** Every value names the arguments it may have been made
from, whatever instruction made it, and keeps them through a join, a sum, a multiple and its low half.
Such a value stands in a general register or in a stack slot the function alone writes, and nowhere
else: put anywhere else, or taken by an instruction with no rule, it is `lost`, and so is one an access
or a call uses that is not the pointer itself at an offset. A new or a rare instruction can so make an
argument incomplete. One that is not complete looks whole only where something assumed, as listed
below, does not hold.

**How it reads.** What each register, stack slot and vector holds before an instruction is what all
the ways to it agree on: an argument, a stack address or an address of the image, with a constant
and the possible steps of an index; a number; or nothing. Two offsets of one pointer agree on a
step, two objects on nothing. A function called or jumped to by address is read for the numbers it
is given, and a compare of two numbers takes one way: so a mode an export passes on picks the mode's
own accesses. Calls inside a ring of functions that call one another are not followed, so what a
function is read as does not depend on which export led to it. The same access by several calls is
written once, with the fewest calls, the lowest addresses first.

### The library's own copy

A second reading (`reach/walk/own.rs`) follows the bytes and not the pointer, from each export that
copies something of an argument, into every function called by address with what that very call gives
it. It holds, for each object it can name, which bytes are which argument's: the frame of each function
on the way, the object a call returned or a caller passed, the image's own data. What it has no rule
for shows nothing:

- a write takes the bytes it covers, whether it is made on every way or on one, and the bytes beside
  them stay. One whose place is not known ends every copy, but one in a frame whose address has not gone
  out: it was given to no call and stored nowhere this does not follow;
- two ways that meet keep what both have. A field copied on one way of two is none, but in the
  function's own frame (assumed, below), whether or not the other way can come to the read. Where the
  address itself is the argument on one way and its copy on the other, the bytes are the same;
- a call of a function that is read does what the function does, through whatever address. A call of
  code that is not read ends each copy it is given an address of, at or before the copy's last byte:
  in a register, on the stack, or in an object it is given. An object holds each address stored in
  it, or copied into it with other bytes, at the place it was put, until all bytes of that address
  are surely written over. One stored on one way of two is there, one stored through a pointer that
  is not known may be in every frame whose address has gone out, and what a call was given it may
  have put in any object it was given. A function of the image that is not followed may have put
  there, and in any frame whose address has gone out, whatever address it found. An address that may
  be of any object (found in memory, or returned by such a call) counts as one of every object but a
  frame whose address has not gone out, and so does the address of a variable, for what the variable
  may hold. The address of data that nothing writes does not, nor does the number each guarded frame
  ends with. ⚠ An address is followed as 8 bytes in one register or in one half of a vector: two
  halves of 4 bytes are not one address. ⚠ And an address counted from an object by a number that is
  not known stays in that object, or, counted from the image's constant data, in that data;
- a function with a way that is not known (a jump through a register, a jump or a return with its
  frame open, a direction flag that may be set, a jump to code no extent holds) shows nothing, and a
  call of it ends every copy but one in a frame whose address has not gone out. So does a function in
  a ring of calls. Past 4096 readings for one export, or 48 calls deep, nothing is said of the
  export.

A read is listed only of bytes that one of the argument's `copies` holds: a value the code keeps in
its frame for a while is no copy of a structure, and a register saved and taken back is none either.

⚠ **A read may stand on a way that no run takes.** Both ways of a jump are followed, but where a
compare or a test of two known numbers just before it decides it. So a function that asks twice for
the same thing, or joins two conditions in a register (`setne`, `sete`, `or`), is read on ways that
exclude each other. The bytes are the argument's there too, and what the code would do with them is
what it says; that it ever runs there is not shown. `assumes` says so, and so does the text of each
such read in a layout.

Five things are assumed of it beside the rest (owner, 2026-12-31). They are assumptions and not
measurements: nothing here shows that they hold. tests/reach_own.rs shows each with the case it no
longer covers:

- a call of code not read that is given no address of an object does not write it, even where the
  object's address is also in a variable, or in another object that the call is not given. A function
  that is read and writes the copy through that address ends it;
- such a call given an address behind the copy's last byte does not write the copy, for the object is
  the library's copy and not one around it. One given the last byte's address, or any before it, ends
  the copy. The last byte is the one the copy had when it was made, also where the library has
  written its own bytes there since;
- a store to a variable of the image by the variable's own address writes that variable alone, and no
  object the library has by a pointer. A store through a pointer that is not known ends the copy;
- a function does not read bytes of its own frame that nothing on the way there may have written. So a
  copy made there on one way of two is what it reads where they meet. A write on the other way that
  may be of those bytes ends the copy, and so does the frame's address given to a call or stored. Of
  any other object, a caller's frame too, a copy on one way of two is none;
- a pointer the export's caller passes, or puts in what it passes, is of no object the library
  holds, so a call given it leaves the copy. A store through it ends the copy all the same, and a
  pointer found where that one points is as any found in memory. The assumption is not used of an
  object whose address the library is seen to hand out: that the export returns, or stores through
  its argument or a pointer in it, or, in the image's data, that any export of the image does. A
  call given a copy of the caller's structure, by its address or whole on the stack, is given the
  caller's pointers in it, and so is counted as given each such object. ⚠ An object the library has
  by a pointer alone, as one it allocated and keeps the address of, has no name two exports share:
  that another export hands it out is not seen, nor what a function that is not followed hands out.
  A handle that is such an object's address is where this assumption would fail: one export makes
  the object and keeps it (`GP = h;`), and another is a getter (`S *get(void) { return GP; }`).
  ⚠ Nor is a variable seen as handed out where its address comes out of the image's constant data
  (`static const struct { X *p; long n; } t = { &H, 1 }; *out = t;`), where it is given to a function
  of the caller's (`cb(&H)`), or where the variable itself is exported.

A call given the caller's pointers counts as given each object handed out, and each address in it.
What is in a variable handed out is not known, and may be the address of any object. An object is
handed out where the value returned or stored is an address of it, or is made into one on any way;
the second word of a structure of two that is returned (`rdx`) is returned as the first is. ⚠
Half an address (its lower 32 bits, the upper ones 0) hands out nothing, and where the export
returns what code not read returned, that is an object of its own: that it may be an address the
call was given is not seen, which is the limit above.

Two more things are assumed (accepted by the owner, 2027-01-01):

- `memset` is taken by its name for the function of that name, as `memcpy` and `memmove` are: it
  writes as many bytes as its count says, or any number where that is not known, and puts no address
  in them;
- an import puts no address in an object it is given but those this very call was given, those left in
  the registers it has no ceiling for among them. One that an earlier call was given, and that the
  import's library kept and now writes there, is not seen in that object: a later call given the
  object by the library is then not counted as given that address.

What the ceilings rest on counts here as well: a register that an earlier call left as it is, on any
way, is no argument of the next.

### How many registers an import takes

A register that still holds the pointer at a call hands it to nobody where the callee does not take
that register. A function of the image is read, so that is seen. Of an import it is known from its
measured arity ceiling, in the `core` file of the library that provides it, of the same platform and
firmware (atlas-measure's `reach::ceiling`). The ceiling counts only where it is a proof:

- its basis is the one the caller sweep writes, method and assumption, by their ids. That basis bounds
  the integer registers from above by something seen: a caller compiled against the prototype left the
  register as an earlier call had left it, so the function has no such argument. One caller is enough.
  A register no caller was seen to set is no evidence there, and gives no ceiling;
- it is of the function's own callers, not taken over from a wrapper or its callee (`via`);
- the record does not contradict it: no floor above it, no contradiction noted, no SDK gate whose
  arms differ, no other image;
- the function is not variadic, whose callers set as many registers as they pass, nor is one it
  passes its registers on to, where the library's records have that one. The prologue shows that,
  and a system call's stub has none: its ceiling counts only where the kernel is known to read no
  more. PS5's `ioctl` is why: its callers show 2, and it takes three.

Three imports are held to less than was measured. `__stack_chk_fail` takes no register. It is
`void __stack_chk_fail(void)` by the platform's ABI, which the compiler calls and no person, giving it
nothing, and it does not return. The caller sweep cannot show that, because the compiler need not
clear a register before the call. And `strncpy` (owner, 2026-12-31) and `wcsncpy` (owner,
2027-01-01) are each assumed, not measured, to take the three arguments of the C standard's
prototype, or fewer where the measured ceiling is lower. It holds for these named C functions only:
`reach::ceiling` names them one by one, each because a reading needed it, and says nothing of any
other function of the standard.

Without a ceiling an import may take all six. A ceiling is one of the registers alone: what a call
may find on the stack, a register a callee keeps and memory are read as they are without it.
`measure --all` makes the reach files after the `core` files, from what it has just measured, and
none of a platform where a library failed; `--kind reach` refuses a `core` file of other code; and
`--check` names a file whose ceilings are others now.

**What it assumes** is written in every file (`assumes`), and tests/reach_walk.rs shows for each
what the reading says where it does not hold (what the library's own copy assumes beside is
[above](#the-librarys-own-copy)):

- a callee writes at or above the address it is given, never below it. A stack slot below every
  stack address the function takes is then the function's own;
- a function is told apart for at most 64 different sets of constants; the next is read for any, so
  an access may be written that its constant excludes;
- a pointer moved by an index stays in the object it started in, and an index computed in 32 bits
  does not wrap;
- a string instruction runs upwards as a function begins; one that turns them loses what is alive;
- a callee keeps rbx, rbp, rsp and r12 to r15. What it leaves in another register but rax and rdx is
  nobody's by the convention, and hand-written code does not hold to it: the AES routines of PS5's
  libSceSsl call helpers and go on using rdi, rsi and r11. So such a register used before it is written
  again is `unknown-pointer` for what it may hold, and so is one that a function called reaches
  something through. One that a function called only hands on or stores, or that is there at a jump
  to code not read, is not named;
- what a callee finds in a register that passes no argument is nobody's;
- an import takes no register past its ceiling: its callers were compiled against its prototype; and
  `__stack_chk_fail` takes none, by the platform's ABI. A function its library does not export, and
  to which it passes its registers on, is not variadic: no record says so of it;
- the flags, and a register taken from itself, hold nothing of a pointer;
- the handler of an exception is not read, and nothing says so.

**It is held to the runs.** A store test (atlas-measure's
`the_reading_of_the_code_and_the_runs_give_the_same_offsets`) reads every library of both platforms
and compares each access a run recorded with the reading of the same instruction through the same
argument, those the file does not list with it: it fails at the first whose offset or width the
reading does not have, and at one that an argument followed completely, or not used at all for the
reading, does not have.

**What may rest on it.** `atlas_choices::reach` lays the file over the library's structures as they
are read, under `reach` of the layout of the argument's key; no other file of measured/ changes. A
file of another image than the library's measurement is refused. Where a field may begin by it, which
size it gives and what is a clear is said once, in
[names-schema.md](names-schema.md#where-a-field-begins-and-what-the-code-was-read-doing-atl-10787).

`measure --all` makes these files with the rest. `measure --all --kind reach` makes them alone, in a
minute, since nothing but the `core` files is needed beside the image, and four libraries at once are
read (what the library reads of its own copies takes the most); with `--check` it compares
them. Into the project's own measured/ it writes each file whose bytes differ and, where that leaves
no file stale, records this orbatlas's measuring digest in orbatlas.toml; otherwise it names the
first stale one and leaves the digest. No other kind is made alone.

## SDK gates

A function's `sdk_gates` are the compares of the compiled SDK (`sceKernelGetCompiledSdkVersion`'s
answer) with a constant, in the one shape `atlas-measure`'s gates.rs reads (decision-23), each arm
run apart with the value planted. They are read from the code, not from the run: in the
function's own code, and in every function of the image its code reaches through direct calls and
tail jumps (ATL-60.1). A tail jump is a direct `jmp` out of the function it is in, to where another
function starts (an export's `st_size` or an `.eh_frame` entry); a jump to anywhere else is not
followed, nor is an indirect call or jump. A function whose gates cannot be read (an indirect jump
in it) is passed through to the functions it calls.

Each gate says in `reached` how its function is reached first: `own` (the function's own code),
`call` or `tail_jump` (the last step), `depth`, the calls between the function's entry and it (a
tail jump adds none), and `from`, the instruction that went in. The fewest calls win, then a call
before a tail jump, then the lowest instruction.

A function more than six calls deep is not read: six is the deepest any gate lies from an export
in ATL-60's survey of the 11.00 store, which walked no deeper. The walk costs little (each
function is read once per image); what a gate costs is its arms' runs, and those grow with the
gated exports, not with the depth. In the 22 libraries measured today the deepest
gate is three calls down on PS4 (sceAudioOutExPtOpen's) and one on PS5.

A gate the run does not reach is read all the same, and its arms are run: where nothing measured
differs between them, `differs` is empty. A gate written before ATL-60.1 has no `reached`.

A gate's callers (ps4-abi ABI-121) are divided by arm only where its arms differ in a measured
fact: a site then counts toward the arm its image's SDK selects, and a system module's site, which
states no SDK, toward none (`sdk_arms`). A gate whose arms differ in nothing measured keeps its
callers: each site counts toward every arm, and the record's ceilings are made from all of them, as
at a function with no gate (decision-23, owner 2026-10-12).

## The values a result takes

For an argument the measurement gives what callers pass; for the result, besides its width
(`returns`, `return_use`), which values occur and where (ATL-86). Both are read from the code, not
from a run, and say nothing of what a value means. Control leaves an instruction as it does for
the kernel's calls (atlas-probe's `form::flow`, ATL-96): an `int n` other than `int 3` goes on to
the next instruction, and `int3`, `ud2` and `hlt` end a path.

- **`returned_values`**, per function: each way out of its code and what it leaves in `rax`. The
  code read is the function's over its extent (its `st_size`, else the `.eh_frame` entry starting
  there) and that of every function a direct jump out of it lands at the start of, a tail jump as
  the SDK gates read one (at most 64 functions). From each `ret` reachable from the entry every
  path is walked back, splitting where several instructions lead to one, until `rax` is settled
  or the path reaches the entry; no instruction is twice on one path, so a loop is walked once
  round. An exit is `{at, in, value, signed, bits, set_at}` (`in` the function whose code holds
  it, `set_at` the instruction that set the constant), or `{at, in, none, set_at?, to?}` with why
  there is none: `entry` (what the function was entered with), `call`, `load`, `address`,
  `computed` (from a value not known), `other` (an instruction the reading does not follow:
  `setz al`, `cmove`, a `syscall`), `paths` (more than 256 paths, or one longer than 4096
  instructions), `indirect_jump`, `jump_out` (`to` where no function starts: an import's entry).
  Every exit is listed, each distinct one once: a path the reading cannot settle is said, never
  dropped. A function whose code does not decode says so in `not_established.returned_values`.
- **`callers[].result_compared`**, per call site a run reached: from the instruction after the
  call, every path through the caller's function, both ways at each conditional jump, the result
  held in `rax` and in each register it is moved into (`mov ebx, eax`), until it is overwritten, a
  call or a `ret` takes it, a switch reads it, or the path leaves the function or comes back onto
  itself (`ends`). A register any other instruction writes, a load (`movzx eax, byte [rbx]`) among
  them, no longer holds it; one the result is written into in 8 or 16 bits (`mov cl, al`) holds it
  in those alone, and a compare of more of the register is not one of the result. A compare is a
  `cmp` of a holder with an immediate, a `test` of one with itself (0), or an `add`, `sub`, `inc`
  or `dec` of one whose flags a jump reads (`dec eax; je` compares with 1). What was taken off
  wraps at the width it was taken off at (`dec al; movzx eax, al; cmp eax, 0xff` compares with 0),
  and a compare no result can make equal (0x100 of a zero-extended byte) is left out. Each is
  `{at, register, bits, value, signed, offset, jump}`, `offset` what was taken off the result
  before it and `jump` the conditional jump that reads its flags (`{at, condition, target}`).
  `complete` is false where a bound cut the walk. In CUSA05952's eboot.bin, `fn_a64c30`'s call of
  sceImeDialogGetStatus compares the result with 0 (`test eax, eax; je`), 1 (`cmp eax, 1; je`) and
  2 (`cmp eax, 2; jne`), and the function's own code returns 0, 1 or 2 on the paths that set a
  constant, and a callee's value on one more.
- **`result_compares`**, per function and per corpus file: over the sites read, how many compare
  the result with a constant, each value with how many sites, how many end at a switch and how
  many were not read whole, with the method and the assumptions.

Generated the same twice, like every fact here; the digest of the `values` kind names the code that
reads them.

## `--all`: measured/ regenerated

`measure --all` regenerates measured/, the way ps4-abi's ingest regenerated its own, for PS4 and for
every other platform `store.needs` names a firmware of, each from its own root (`measured/ps4/`,
`measured/ps5/`, the same shape below each):

- every library's directory `<lib>/`, at the reference firmware, with its inputs found as
  `--library` finds them;
- every `firmware/<fw>/<lib>/`, at its own firmware;
- every `callers/<id>/<lib>/`, from the store's corpus `<platform>/callers/<id>`, using the corpus
  name and budget its `core.json` records (ps4-abi's `ingest-callers --regenerate`);
- each platform's `hardware/` and `firmware/<fw>/hardware/`, from the project's hardware/ and
  external/ps4libdoc (a PS5's runs from the exports in `measured/ps5/`), exactly as `ingest-klog` writes them. The raw captures are checked by
  `ingest-klog --raw`, not here.
- the platform's identity files ([above](#the-same-code-across-images)), from every image of the
  reference firmware in the store: made together every run, since a class spans images; then only
  the files whose bytes differ are written. A library at another firmware has none. What is made is
  held to the validator, the files to one another, before any is written.
- each library's `reach.json` at the reference firmware
  ([above](#what-the-code-reaches-through-each-argument)), held to the validator before it is
  written. A library at another firmware has none.

**Every file is produced and compared** (owner, 2026-12-16, amending decision-26 §3).
`measure --all` computes exactly what `measure --all --check` computes, from the current project,
store and pinned inputs. It writes only files whose bytes differ, including missing files. An equal
file is left untouched: the same bytes, no rewrite and no mtime change. No digest or staleness
predicate bypasses production or the comparison. Corpora always use their freshly measured callee.
The summary counts files written and files kept.

A no-op `--all` costs as much measuring work as `--all --check`: both produce every file. The caller
sweep cache can reduce that work for both; it does not replace the output comparison.

Into the project's own measured/ (no `--out`, no `--check`), it runs as the desktop's Regenerate
does (below): the files are made beside measured/, which is swapped for them only once every one
was made, and this orbatlas's measuring digest is then recorded in orbatlas.toml. A failed run
leaves measured/ and orbatlas.toml as they were.

Which libraries and corpora are regenerated is decided by the directories measured/ holds. A file
there that nothing regenerates is reported and never removed. `README.md` is exempt, because a
person wrote it. Every document is validated. `--out <dir>` writes into another directory in place
of measured/. `--check` produces the same files, compares every file with what is there, reports
each difference, and says a file whose digest is stale as stale (`stale: made at digest …, and this
orbatlas makes it at …`); it writes nothing. A check exits 0 only when every file matches.
Regeneration exits 0 after every file was successfully produced and no orphan was found.

Every caller sweep resumes from the sweep cache (`$ORBATLAS_SWEEP_CACHE`, else
`~/.cache/ps4-abi-sweep`), which is keyed by the digest of what the sweep reaches (build.rs's
`SWEEP`, derived from the code by tests/measuring_sources.rs): an edit of the ingest, or of any kind's
own code but the sweep's and the walk's, leaves it warm. `--no-cache` turns the cache off. The
reference's measured/ (22 libraries on PS4, 22 on PS5, 63 corpus directories, 6 hardware files) is
made whole from a cold cache in about 71 minutes on the owner's machine (2026-10-17); after an edit of
one kind's code (`ingest/values.rs`) it was made again in under a minute, the sweep cache warm, every
library measured and only the 107 `values.json` files rewritten, the other 302 files kept byte for
byte. An edit of `base`'s code rewrites every file, in about the same minute.

atlas-cli's store test holds `--all --check` to the reference's measured/ at its HEAD (decision-22),
on the owner's store, and another holds every file of HEAD's measured/ to this orbatlas's digest of
its kind; both are red after a change to the code a kind is made from until orbdata is regenerated.
It replaced atlas-measure's tests/parity.rs.

## From the desktop

The desktop runs the same paths as atlas-api's **jobs** (ATL-12), each in the row of Project it
belongs to (ATL-55.10): a firmware dump and a title from their panels (`store add-firmware`, `store
add-callers`; also the palette's Add a firmware dump to the store… and Add a title to the
store…), Measure in the row of a library the store exports with no measured/ file (`measure
--library`; also the palette's Measure this library, for the library looked at)
and the measurements' card's Regenerate measurements (`measure --all`). Each is also in the
command palette. A person picks a job's inputs, never a number.

- A job is started against the project's revision and refused, naming the field of its form
  (`dump`, `platform`, `firmware`, `dir`, `id`, `library`), before it runs. One runs at a time, and
  a measuring job is refused while the session has unsaved edits.
- It runs on a thread of its own. Its lines are atlas-cli's, with the host's paths shown as the
  project names them (`measured/…`, `<store>/…`, `~/…`), and Regenerate counts its files.
- What it makes for measured/ is written into `.orbatlas-job-<pid>-<n>/` beside the data and moved
  into place only when the job is **finished** after it succeeded: Measure's files are renamed into
  the library's directory; Regenerate hard-links every equal file into staging, preserving its
  bytes and mtime, renames measured/ aside, renames the new one in, records this orbatlas's
  measuring digest in orbatlas.toml (the commit is left as it was) and removes the old one, putting
  both back where either step fails. The digest's note and its card then go. A failed or cancelled run leaves
  measured/ and orbatlas.toml as they were, and its directory is removed.
- **Cancel** is seen between two files. A measuring job is Cancelled at once; the file it was
  measuring may run on unseen, and its output is never applied. A store add stops before its next
  file, removes what it copied and puts the manifest back as it was.

### Finding a syscall's callers

`atlas-cli kernel --syscall 612 [--platform ps5]`, run in the data project, reads the
selected platform's current measured/ root (PS4 by default). It lists stubs with their NIDs
and names from names/, ps4libdoc or ps5rs, inline syscall sites, and in-image stub calls.
For every measured importer of a stub's NID it reads the matching store image, located by
its measured SHA-256, and prints each site's address, class and containing function.
Direct callers are followed upward to an export, a function with no direct callers, a cycle,
or eight edges; the stopping reason is printed. A site outside the image's function table
is marked `function unknown`.

Each import's call, tail, indirect and ref totals are printed beside its measured totals.
A mismatch, missing store image, changed image or unread input is reported and returns exit
code 1; the measured portion remains visible when an importer cannot be read. The command
writes no files and changes no measurement digest. Its call sites have the linear decoder's
limits described in kernel.json's imports method; a reference does not establish a call.
