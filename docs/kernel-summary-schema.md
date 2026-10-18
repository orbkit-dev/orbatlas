# kernel-interfaces.json — the kernel summary (`orbatlas-kernel-summary/2`)

`include/<tree>/kernel-interfaces.json` (`include/orbis/` for PS4, `include/prospero/` for PS5)
lists the kernel interfaces that one platform's measured system libraries use. `atlas-cli generate`
writes it beside the headers, together with five flat tables that hold the same rows:
`kernel-syscalls.csv` and `kernel-ioctls.csv` (ATL-88 stage 1), `kernel-devices.csv`,
`kernel-sysctls.csv` (stage 3) and `kernel-not-read.csv` (ATL-97).
`crates/atlas-generate/src/kernel_summary.rs` writes all six, and this page is their
specification. The schema is `/2` since stage 3 (decision-28 point 8): its
tables are added beside stage 1's and stage 2's, which keep their keys.

The summary is built from fields that measured/ already records. Nothing is measured to make it.
It reads every library directly in the newest root of the platform (`measured/ps4/` for PS4,
`measured/ps5/` for PS5), its files assembled (decision-26). Each is read as the image measured it, before any caller corpus or
console measurement is laid over it, and the kernel record of every image of the root's `images/`
(ATL-88 stage 2). No root of another platform and no other firmware is read (decision-20).

## What the summary says, and what it does not

- **Numbers only.** The summary never says what a syscall number or an ioctl command does. A PS4
  number is not known to be FreeBSD's syscall of that number, because Sony reused some numbers.
  PS5 has no syscall table at all.
- **Only what a measurement found.** A run follows one path through a function. A number on a
  path that no run took is missing. A command that is computed, read from memory or passed on
  is not decoded, so it is not listed.
- **Names come from names/ only.** A function is named where its NID is the NID of a `function`
  in the platform's names/ (measurement vs choice). Names from ps4libdoc are never used here.
- **No instruction bytes, no code.** The summary holds only numbers, NIDs, library names and
  the names that names/ gives.

## The document

```json
{
  "schema": "orbatlas-kernel-summary/2",
  "platform": "ps5",
  "firmware": "7.00",
  "libraries": ["libSceTiny", "libkernel"],
  "syscalls": [
    {"nr": 54, "reached_by": [
      {"library": "libSceTiny", "nid": "AAAAAAAAAAA", "name": "sceTinyIoctl", "how": ["run", "stub_call"]},
      {"library": "libkernel", "nid": "BBBBBBBBBBB", "how": ["stub"]}
    ]}
  ],
  "ioctls": [
    {"command": "0xc0084401", "direction": "in_out", "size": 8, "group": "0x44",
     "group_char": "D", "number": 1,
     "uses": [{"library": "libSceTiny", "nid": "AAAAAAAAAAA", "name": "sceTinyIoctl",
               "position": 1, "offset": 0, "bits": 32}]}
  ]
}
```

(Every NID, name and number in this example is made up.) The file is written as pretty JSON with a
two-space indent and ends with a newline. Keys appear in the order shown. Generating from the same
inputs twice gives the same bytes.

### Top level

| key | | |
|---|---|---|
| `schema` | string | `orbatlas-kernel-summary/2`. A change that is not additive gets a new number. |
| `platform` | string | `ps4` or `ps5` |
| `firmware` | string | the firmware of the root that was read (`11.00`, `7.00`) |
| `libraries` | array of strings | every library file read, sorted. This list is complete even where a library reaches nothing. |
| `images_scanned` | integer, optional | how many distinct images' kernel records were read, the libraries' and those of `images/` (ATL-88 stage 2, [below](#images)); left out where no file holds one |
| `syscalls` | array | one row per syscall number, sorted by `nr` |
| `ioctls` | array | one row per ioctl command, sorted by the command's value |
| `devices` | array, optional | the paths a watched call opens and the listed strings no call is seen to open, sorted by path ([below](#devices)) |
| `sysctls` | object, optional | the sysctl MIBs and names the images give ([below](#sysctls)) |
| `mmaps` | array, optional | the protections and flags given to `mmap` and `mprotect` ([below](#mmaps)) |
| `named` | array, optional | the names given to functions that name an object ([below](#named-objects)) |
| `not_read` | object, optional | what the stage 3 sections do not read, counted by reason ([below](#not-read)) |
| `not_read_sites` | array, optional | every site `not_read` counts, each with its image, function, callee and reason (ATL-97, [below](#sites-not-read)) |

If a root holds no library file, the document still exists and its three arrays are empty. The
six stage 3 keys are left out where they would be empty, so a root whose kernel records hold no
stage 3 fact gives stage 2's document under `/2`.

### A syscall row

| key | | |
|---|---|---|
| `nr` | integer | the number found in rax |
| `reached_by` | array | every function that reaches the number, once each, sorted by (`library`, `nid`); empty for a number only an image reaches |
| `images` | array, optional | every image whose kernel record reaches the number, once each, sorted ([below](#images)); left out where none does |

Each entry of `reached_by`:

| key | | |
|---|---|---|
| `library` | string | the library file it is measured in |
| `nid` | string | the export's NID |
| `name` | string, optional | the name names/ declares for this NID. The key is left out where names/ has none. |
| `how` | array of strings | every way the function reaches the number, each once, in this order: |

| `how` | read from | what it means |
|---|---|---|
| `run` | `functions.<nid>.syscalls[].nr` | a run of the function reached the syscall instruction |
| `stub_call` | `functions.<nid>.stub_calls.calls[].nr` | the function calls a syscall stub directly; this is read from its code without running it |
| `stub` | `functions.<nid>.syscall_stub.nr` | the export is itself a syscall stub (PS5, ATL-68) |
| `gate_arm` | `functions.<nid>.sdk_gates.arms[].syscalls[]` and `.stub_calls[]` | a run of one arm of the function's SDK gate reached the number |

### Images

ATL-88 stage 2. Each library's measurement holds its image's kernel record (`kernel.json`,
docs/measure.md): the stubs at its function starts, the direct calls of them, and its imports with
their call sites; every other image of the store has its record in `images/<image>/kernel.json`.
The summary joins the records of every library file read and of every image of `images/`, each
image once (by the file name and the sha256 its record gives), and lists under each number every
image that reaches it:

```json
{"nr": 54, "reached_by": [],
 "images": [
   {"image": "libSceTiny.sprx", "how": "import_stub", "via": "BBBBBBBBBBB", "from": "libkernel.sprx"},
   {"image": "libkernel.sprx", "how": "stub", "via": "BBBBBBBBBBB"}
 ]}
```

| `how` | read from | what it means |
|---|---|---|
| `stub` | `kernel.stubs.found[].nr` | a function of the image is a stub; `via` is its export's NID, absent for a stub no export names |
| `stub_call` | `kernel.stub_calls.functions[].calls[].nr` | a function of the image calls a stub of its own image directly |
| `import_stub` | `kernel.imports.found[]` | the image calls, jumps to or calls through the slot of an import (`via`) that another image read (`from`) exports as a stub: the number that stub puts in rax. An import named only by a reference reaches nothing |

Each entry has `image` and `how`, and `via` and `from` where they apply. `conflict: true` marks a
NID that is exported as a stub with more than one number (by two images, or twice by one): it is
listed with each number, never resolved. An image of `images/` counts as a library's image does,
but is of no library: it is not among `libraries` and no function of it is in `reached_by`.

### An ioctl row

Each command comes from `functions.<nid>.ioctl_fields.fields[]` where `command` reads as `0x<hex>`
and decodes by FreeBSD's `sys/sys/ioccom.h`. A field whose `command`, `position` or `offset` is
missing or does not read is left out.

| key | | |
|---|---|---|
| `command` | string | `0x` followed by eight lowercase hex digits |
| `direction` | string | `void`, `out`, `in` or `in_out` (`IOC_VOID`, `IOC_OUT`, `IOC_IN`, both) |
| `size` | integer | the parameter length in bytes (`IOCPARM_LEN`) |
| `group` | string | the group byte: `0x` and two hex digits |
| `group_char` | string or null | the group as one character where it is printable ASCII (`0x21`–`0x7e`); otherwise null |
| `number` | integer | the low byte of the command |
| `uses` | array | every field a function stored into the command's argument, sorted by (`library`, `nid`, `position`, `offset`); a repeated field appears once |

Each entry of `uses` has `library`, `nid` and an optional `name`, as a syscall row's entries do,
plus three more keys:

| key | | |
|---|---|---|
| `position` | integer | the argument whose stored value was seen |
| `offset` | integer | where the value was stored in the structure, in bytes |
| `bits` | integer or null | how wide the store was, or null where it is not known |

### Stage 3: the kernel records' calls, syscalls and strings

ATL-88 stage 3 (decision-27, decision-28). Each kernel record (docs/measure.md, "What is passed
at a watched call") holds what its image passes at each call of a watched function (`calls`), its
inline syscalls (`syscalls`) and its `/dev/` strings with what refers to them (`strings`). The
summary joins them over every record it reads, each image once. A function of an image is named
by a **site reference**:

| key | | |
|---|---|---|
| `image` | string | the image's file name, as its record names it |
| `function` | string | the function's start, `0x` and lowercase hex |
| `nids` | array of strings, optional | the NIDs of its exports, sorted; absent where it is no export |
| `name` | string, optional | the name names/ declares for the first of `nids` it names |

An inline syscall's number is listed under its syscall row's `images` with `how: inline`.

#### Devices

One row per path a watched call opens (position 0 of `open` and `_open`, position 1 of `openat`,
where that position is a string), and one per string of a record's `strings` (a `/dev/` path)
that no watched call is seen to open: the gap shows. A name given to `shm_open` is a named
object's, not a device's (decision-29 point 3).

| key | | |
|---|---|---|
| `path` | string | the path |
| `opened` | boolean | whether a watched call is seen to open it |
| `via` | array of strings | the functions that open it (`open`, `_open`, `openat`), sorted |
| `flags` | array of strings | the flags given with it (`open`'s position 1, `openat`'s 2), `0x` hex, by value |
| `sites` | integer | how many sites open it |
| `images` | array of strings | every image that opens it or holds it as a listed string, sorted |
| `functions` | array | every function that opens it, as site references, sorted |

An **ioctl row** gains, beside its stage 1 `uses`: `devices`, the paths an fd given with the
command at a site was opened from (its position 0 the result of a watched open of the same image
whose path is a string), and `images`, every function of an image that gives the command to ioctl
at a site, as site references; each left out where empty. A command whose fd is of any other kind
(passed in, loaded) joins no path. A command only an image's site gives is a row of its own, with
no `uses`.

#### Sysctls

`sysctls.mibs`: one row per MIB an int-array value of `sysctl`'s position 0 gives (`mib`, its
entries), sorted by the MIB; `sysctls.names`: one row per string `sysctlbyname` or
`sysctlnametomib` is given (`name`, `via` the functions), sorted by name. Each with `sites` and
`functions`.

#### Mmaps

One row per (`callee`, `prot`, `flags`): `mmap`'s positions 2 and 3, `mprotect`'s position 2.
Each is the one value its position holds on every path of a site, `0x` hex, and is left out where
the position holds none or several. With `sites` and `functions`; sorted by (`callee`, `prot`,
`flags`).

#### Named objects

One row per (`callee`, `position`, `name`): the strings given to `sem_open`, `sem_unlink`,
`shm_open` and `shm_unlink` at position 0, and every string an `any` row's position holds (the
`sceKernel*` and `scePthread*` rows of the watched table). `nid` is the callee's NID. An `any` row
has `declared`: `true` where names/ declares the function's parameters, and then only positions
below their count are listed; `false` where it declares none, and all six are listed
(decision-28 point 7). A row of a prototype has no `declared`. With `sites` and `functions`;
sorted by (`callee`, `position`, `name`).

#### Not read

| key | | |
|---|---|---|
| `calls` | object | watched sites not read, by reason (`indirect-jump`, `too-many-states`, `too-many-paths`, `unreached`, `undecodable`, `no-function`): the sites decision-27 D7 and decision-30 refuse are counted here |
| `positions` | object | positions of the sites read that are not established, by reason, each (site, position, reason) once |
| `syscalls` | object | inline syscalls not read, by reason |
| `numbers` | object | syscall numbers not established, by reason |

Each a map of reason → count, sorted by reason.

#### Sites not read

`not_read_sites` (ATL-97, a key added under `/2`: a reader of `/2` that does not know it reads the
rest as before) lists every site that `not_read.calls` and `not_read.syscalls` count, each once,
so a consumer can say that a fact is not known because these sites were not read. The counts
stay, and equal the list: for each reason, `not_read.calls` is the number of entries of `kind`
`call`, and `not_read.syscalls` of `kind` `inline-syscall`. Absent where no site is refused.

| key | | |
|---|---|---|
| `image` | string | the image's file name, as its kernel record names it |
| `sha256` | string | the sha256 of the image's bytes |
| `kind` | string | `call` (a site of a watched function, `calls.not_read`) or `inline-syscall` (`syscalls.not_read`) |
| `at` | string | the site's address, `0x` and lowercase hex |
| `function` | string, optional | the start of the function holding it; absent with `no-function` |
| `nids` | array, optional | the NIDs of that function's exports, sorted; absent where it is no export |
| `name` | string, optional | the name names/ declares for the first of `nids` it names |
| `callee` | object, optional | the watched function called: `name`, `nid`, `library` (optional); absent for an inline syscall |
| `reason` | string | `no-function`, `undecodable`, `indirect-jump`, `too-many-states`, `too-many-paths` or `unreached` (docs/measure.md) |
| `about` | string, optional | what `undecodable` and `indirect-jump` are about: an address |
| `limit` | integer, optional | the limit `too-many-states` (512) and `too-many-paths` (2^64 − 1) name |

Sorted by (`image`, `sha256`, `kind`, `at` by its value). An image read twice (a library's record
and its `images/` file) is listed once.

## The CSVs

The CSVs hold the same rows in the same order as the JSON, flattened. Each file starts with a
header line. Fields are separated by commas, and every line, the last included, ends with `\n`.
A field is quoted only where it holds a comma, a quote or a line end, and a quote inside a quoted
field is doubled (RFC 4180). An optional field that is absent is empty.

`kernel-syscalls.csv` has one row for each (number, function) pair. Its `how` field joins the
`how` values with `;`:

```
platform,firmware,nr,library,nid,name,how
ps5,7.00,54,libSceTiny,AAAAAAAAAAA,sceTinyIoctl,run;stub_call
ps5,7.00,54,libkernel,BBBBBBBBBBB,,stub
```

`kernel-ioctls.csv` has one row for each (command, use) pair. A command with no use gives no row:

```
platform,firmware,command,direction,size,group,group_char,number,library,nid,name,position,offset,bits
ps5,7.00,0xc0084401,in_out,8,0x44,D,1,libSceTiny,AAAAAAAAAAA,sceTinyIoctl,1,0,32
```

`kernel-devices.csv` has one row for each (path, function) pair, and for a path no function
opens, one for each image that holds it. Its `via` and `flags` fields join their values with `;`,
its `nid` field a function's NIDs:

```
platform,firmware,path,opened,via,flags,sites,image,function,nid,name
ps5,7.00,/dev/tinydev0,true,open,0x2,1,libSceTiny.sprx,0x2000,AAAAAAAAAAA,sceTinyOpen
ps5,7.00,/dev/tinydev1,false,,,0,libSceTiny.sprx,,,
```

`kernel-sysctls.csv` has one row for each (MIB, function) pair, then one for each (name,
function) pair. A MIB is written with its entries joined by `.`:

```
platform,firmware,kind,sysctl,via,sites,image,function,nid,name
ps5,7.00,mib,1.14,sysctl,1,libSceTiny.sprx,0x2000,AAAAAAAAAAA,
ps5,7.00,name,kern.tinyname,sysctlbyname,1,libSceTiny.sprx,0x2040,AAAAAAAAAAA,
```

`kernel-not-read.csv` has one row for each site not read. Its `nid` field joins the function's NIDs
with `;`; `callee` is the watched function's name, or `inline syscall`:

```
platform,firmware,image,sha256,kind,at,function,nid,name,callee,callee_nid,callee_library,reason,about,limit
ps5,7.00,libSceTiny.sprx,1111…1111,call,0x4100,0x4000,AAAAAAAAAAA,sceTinyOpens,open,EEEEEEEEEEE,libkernel,too-many-states,,512
ps5,7.00,libSceTiny.sprx,1111…1111,inline-syscall,0x6010,0x6000,,,inline syscall,,,unreached,,
```

(The sha256 is shortened here; the file holds its 64 digits.)

## On the site

The site's `kernel-interfaces.html` is read from the `kernel-interfaces.json` of each tree of
`include/`. It has a section for each platform, with that platform's numbers, commands and the
six files to download, and, where the summary read images' kernel records, the images that
reach each number, each command's paths and the functions that give it, and the stage 3 tables:
devices, sysctl MIBs and names, mmap and mprotect, named objects, what is not read, and each
site not read (its image, function, address, callee and reason). When the
site covers both platforms, the page also lists the numbers and the commands found on both, only
on PS4, and only on PS5, and, where both read kernel records, the device paths opened, the
sysctls and the named objects likewise. A function listed on that page
links to its own function page wherever the site has one. Each function page that the summary
lists has a "Kernel interfaces" card that links back to its rows on the page. If a tree of
`include/` has no `kernel-interfaces.json`, the site has no kernel page and no function page
has the card.
