# Measuring in a project

`atlas-cli measure` takes one of three forms. The first works anywhere. The other two run in a
project, with the project's directory as the working directory, over the store
(docs/project-file.md).

```sh
atlas-cli measure --image <elf> --library <name> [inputs...]   # one image, every input a flag
atlas-cli measure --library <name> [--platform <p>] [--firmware <fw>] [--out <file> | --stdout] [--check]
atlas-cli measure --all [--out <dir>] [--check]
```

## `--library`: the inputs, found

`measure --library <name>` finds a library's inputs in `orbatlas.toml` and the store. It then
measures them through the per-image form's own code, so the file it writes is byte for byte the one
the per-image form writes with those inputs. It prints that per-image command line as `inputs:`
before it starts. By default it writes `measured/<name>.json`, or `measured/firmware/<fw>/<name>.json`
for a firmware other than the reference (11.00); on PS5, `measured/ps5/<name>.json` and
`measured/ps5/firmware/<fw>/<name>.json` (ps4-abi decision-29 §1). The rules:

- **The platform** is `--platform`, by default the project's: PS4 where `store.needs` names a PS4
  firmware (or none), else the platform it names a firmware of. Each platform's image is measured
  with its own loader (atlas-image's `Platform`); an image laid out for the other platform among
  the store's (the 7.00 dump's `store.prx`) is named in a note and never measured as this one's. A
  PS5 file carries `image.platform: "ps5"`; a PS4 file carries none (absent means PS4).

- **The firmware** is `--firmware`, by default the platform's reference: 11.00 for PS4, and for PS5
  the first PS5 firmware `store.needs` names (7.00). `store.needs` must name
  `<platform>/firmware/<fw>`, and the store must hold that group.
- **The images looked in** are `<store>/<platform>/firmware/<fw>/system/common/lib`. A library that no image
  there exports is refused, and the refusal names that directory.
- **The image** is `<name>.sprx` when it exports the library. When no such image does, the image is
  the one named after the module that the exporting images share. libkernel_devtoollog is that case:
  only libkernel_sys.sprx exports it, so its image is libkernel.sprx.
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
  Nothing of PS4's table is borrowed. The 7.00 dump holds no kernel and states no table: its
  libkernel's stubs pair a syscall number with an exported NID only, with no name and no arity, and
  no image says which FreeBSD it is built on (no ABI tag note, no symbol versions; ATL-66.4).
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

`--check` compares the result with the file instead of writing it.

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
from a run, and say nothing of what a value means.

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
  itself (`ends`). A compare is a `cmp` of a holder with an immediate, a `test` of one with
  itself (0), or an `add`, `sub`, `inc` or `dec` of one whose flags a jump reads (`dec eax; je`
  compares with 1); each is `{at, register, bits, value, signed, offset, jump}`, `offset` what
  was taken off the result before it and `jump` the conditional jump that reads its flags
  (`{at, condition, target}`). `complete` is false where a bound cut the walk. In
  CUSA05952's eboot.bin, `fn_a64c30`'s call of sceImeDialogGetStatus compares the result with 0
  (`test eax, eax; je`), 1 (`cmp eax, 1; je`) and 2 (`cmp eax, 2; jne`), and the function's own
  code returns 0, 1 or 2 on the paths that set a constant, and a callee's value on one more.
- **`result_compares`**, per function and per corpus file: over the sites read, how many compare
  the result with a constant, each value with how many sites, how many end at a switch and how
  many were not read whole, with the method and the assumptions.

Generated the same twice, like every fact here; the measuring digest names the code that reads them.

## `--all`: measured/ regenerated

`measure --all` regenerates every file of measured/, the way ps4-abi's ingest regenerated its own,
for PS4 and for every other platform `store.needs` names a firmware of, each from its own root
(`measured/` and `measured/ps5/`, the same shape below each):

- every `<lib>.json`, at the reference firmware, with its inputs found as `--library` finds them;
- every `firmware/<fw>/<lib>.json`, at its own firmware;
- every `callers/<id>/<lib>.json`, from the store's corpus `<platform>/callers/<id>`, using the corpus name
  and budget the file itself records (ps4-abi's `ingest-callers --regenerate`);
- PS4's `hardware/` and each `firmware/<fw>/hardware/`, from the project's hardware/ and
  external/ps4libdoc, exactly as `ingest-klog` writes them. The raw captures are checked by
  `ingest-klog --raw`, not here.

Into the project's own measured/ (no `--out`, no `--check`), it runs as the desktop's Regenerate
does (below): the files are made beside measured/, which is swapped for them only once every one
was made, and this orbatlas's measuring digest is then recorded in orbatlas.toml. A failed run
leaves measured/ and orbatlas.toml as they were.

Which libraries and corpora are regenerated is decided by the files measured/ holds. A file there
that nothing regenerates is reported and never removed. `README.md` is exempt, because a person
wrote it. Every file is validated. `--out <dir>` writes into another directory in place of
measured/. `--check` compares every file with what is there, reports each difference and writes
nothing. Either way the exit code is 0 only when nothing differs or fails.

Every caller sweep resumes from the sweep cache (`$ORBATLAS_SWEEP_CACHE`, else
`~/.cache/ps4-abi-sweep`), which is keyed by the measuring digest. `--no-cache` turns the cache off.
The reference's measured/ (22 libraries, 63 corpus files, 6 hardware files) regenerates in about
half a minute on the owner's machine when the sweep cache is warm. After a change to the measuring
code the cache is cold, and the run takes about 45 minutes.

atlas-cli's store test holds `--all --check` to the reference's measured/ at its HEAD (decision-22),
renamed by decision-11, on the owner's store, and another holds HEAD's measured/ to this orbatlas's
measuring digest; both are red after a change to the measuring code until orbdata is regenerated. It replaced atlas-measure's tests/parity.rs.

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
  into place only when the job is **finished** after it succeeded: Measure's file is renamed into
  measured/; Regenerate renames measured/ aside, renames the new one in, records this orbatlas's
  measuring digest in orbatlas.toml (the commit is left as it was) and removes the old one, putting
  both back where either step fails. The digest's note and its card then go. A failed or cancelled run leaves
  measured/ and orbatlas.toml as they were, and its directory is removed.
- **Cancel** is seen between two files. A measuring job is Cancelled at once; the file it was
  measuring may run on unseen, and its output is never applied. A store add stops before its next
  file, removes what it copied and puts the manifest back as it was.
