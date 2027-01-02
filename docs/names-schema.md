# names/ — what orbatlas adds to the schema

`names/<library>.yaml` is specified by ps4-abi's `docs/names-schema.md` at f6c51e4, which
orbatlas carries (`atlas-choices`, `names::read`, `names::write`, `names::check_all`). This page
holds only what orbatlas has added since. Every addition is additive: a file without it reads,
checks and writes back as it did, and a reader that does not know it keeps it untouched.

## Objects (ATL-16)

A person's name for a **data object** an image exports, or imports from another library, keyed by
its NID. The decompiler's C shows the object by this name (a person's name wins over ps4libdoc's,
which wins over ps5rs's, which wins over the bare NID), and says where the name came from. An object this library exports
reaches its header as `extern <type> <name>;`, inside `extern "C"` after the functions, where its
entry has a `type` and measured/ gives its size (`objects.<nid>.size`: the image's symbol table,
`st_size`) and that size is the type's; any other stays out, the section counting it (decision-19,
amending ATL-16's rule). An imported object is its own library's to declare.

```yaml
objects:
- {"nid": "f7uOxY9mM1U", "name": "__stack_chk_guard", "type": "uint64_t", "sources": [{"for": ["name"], "kind": "reading", "image": "libkernel.sprx", "at": "0x5e2c"}, {"for": ["type"], "kind": "reading", "image": "libkernel.sprx", "at": "0x5e2c"}]}
```

One JSON object per line, as a label or a binding is.

| key | | |
|---|---|---|
| `nid` | required | the object's NID: eleven characters of `A-Z a-z 0-9 + -` |
| `library` | optional | the library that exports it, for an object this library imports; left out for this library's own export |
| `name` | required | a C identifier. It need not hash to the NID: where it does it is the export's own name, where it does not it is a person's name for a datum no name is known for |
| `type` | optional | a C spelling; given to a named object only |
| `sources` | required | a clean source (decision-18) backing the `name`, and the `type` where there is one |
| `note` | optional | |

What `check` refuses of an object, each as it is typed:

| code | when |
|---|---|
| `bad-object` | not a JSON object; a `nid` that is no NID; a `name` that is no C identifier; an empty `library` or `type` |
| `duplicate-object` | a second entry for one `nid` and `library` |
| `unknown-key` | a key outside the table above |
| `missing-source` | no source backs the name, or the type |

An object the image does not export, an address of its own data, is named in
`annotations/<platform>/<firmware>/<library>.yaml` as a global instead (ps4-abi decision-38),
keyed to that image: names/ holds what is keyed by a NID, annotations/ what is keyed by an
address.

## No wchar_t (ATL-43)

`wchar_t`'s width is the toolchain's: 2 bytes, unsigned, on Sony's `x86_64-scei-ps4`, 4 on the
FreeBSD target the headers are compiled for. A header of Sony's API that spells it is wrong for one
of them, so no type in names/ spells it: a function's `returns`, a parameter's or a field's `type`,
an object's `type`, a binding's `type`. Qualified, through a pointer, as an array's element, in a
function pointer's parameters, and as a FreeBSD typedef whose chain reaches it (`___wchar_t`,
`atomic_wchar_t`, `<iconv.h>`'s hooks) it is refused alike. Sony's 16-bit wide character is
`char16_t`; a header that spells it includes `<uchar.h>` for C.

| code | when |
|---|---|
| `wide-char-type` | a type spells `wchar_t`, or a typedef whose chain reaches it |
| `undeclared-type` | the generator cannot declare the spelling in both C and C++ |

Save and generation share the header declaration policy. Standard spellings use the standard
headers; other types use includes selected and compiled against the pinned FreeBSD catalog,
not a separate list of POSIX typedefs. A bare header structure name such as `timespec` receives
a typedef of its tag. A spelling that cannot be declared is refused before Save or generation.
Explicit opaque structure pointers receive file-scope tag declarations.

The decompiled C knows a structure declared `opaque` as an incomplete type: `X *` and `X **` are
shown by that name in every function of the library that spells them, and what is read through them stays a cast,
as through a `void *`. A submission refuses `X` by value, which C cannot pass. Fields given to the
structure later show in all those functions without another edit of them.

## No restrict

C99's `restrict` qualifies a pointer, not what it points at, so the argument is passed the same
with it or without it; it is no C++ keyword, and the headers are included from C++ too. names/
never spells it. A parameter taken from a FreeBSD page that spells it (FreeBSD 11's stat(2),
`struct stat * restrict sb`) is written without it (`struct stat *`), its note says so, and a take
leaves out the `restrict` of a type it keeps. A type spelled with it by hand is `unknown-type`,
the message saying how to spell it. A take whose type the check cannot size at all is refused,
with why, rather than leave the argument with no place in the list.

## A type is one line (atl-107.75)

A type has no white space but the space, and no control character, at its ends too: a tab, a line
break or any other is refused, `undeclared-type` in names/ and `bad-type` in annotations/, the
message saying to write a space. Beyond that a type is its words, its stars and `[N]` after them for
an array, in names/ as in annotations/, or a function pointer (below): `int evil; int *` is refused with
the same codes. `check` says a type's spelling first, before what follows from it. A type goes as it is
spelled into a header, a manual page's line, a source the pinned clang reads and the decompiler's
console, which reads one command a line. A name is a C identifier, so it holds none. A file no check
has passed still opens: what is misspelled is not sent to the decompiler, and the C says which entry
and why.

## A function pointer in a prototype (atl-107.71)

A parameter's type and a function's return type may be a pointer to a function, spelled whole and
without a name: `void *(*)(void *)`. The same holds for a prototype in annotations/. The header and the
manual page declare it with its signature, around the name: `void *(*start)(void *)` as a
parameter, `void (*sceFoo(int32_t a))(int32_t)` as a return type. One reader takes the spelling
apart (`atlas_choices::described::FunctionPointer`) for every check, the header, the manual page, the
type pages and the decompiler. Two places do not ask it: a window, which may depend on no crate of
ours, puts the name in by `atlas_api::declared`, held to the reader by a test; and
`include/libc-report.md` writes libc's own parameters as a type and a name side by side.

- Each type of the signature follows the rules of any other type: one that no header and no entry
  declares is `undeclared-type`, `wchar_t` is `wide-char-type`, `restrict` is refused, and a renamed
  structure is respelled inside it. It needs no size.
- A signature may hold another function pointer, as a parameter or as what it returns, arrays with a
  count, which is written as it is spelled and so takes no leading zero, qualifiers, names for its parameters and a closing `...` after at least one parameter.
  `void (**)(int32_t)`, a pointer to such a pointer, is a type of its own.
- Refused as `unknown-type` (`bad-type` in annotations/), the message giving the reason: a malformed
  signature; `()`, which leaves the arguments open in C and means none in C++ (spell `(void)`); a function
  without its `(*)`; an array of function pointers, which a parameter passes as `(**)`; a pointer to
  an array; an array with no count, a count C reads as octal, or more than 4294967295 elements; a tab
  or a line break; a name in the place the parameter's own name goes. A space around that place,
  `( * )`, changes nothing.
- A name inside a signature is held to be an identifier that C and C++ reserve for nothing else, not
  to be no macro of a header (`NULL`), as any parameter's name.
- A field, an object, a binding, a local and a global do not take one.

The decompiler keeps no signature: it is told `code *`, one star for each of the spelling's, for libc's
functions as for ours. A type inside that nothing declares is told apart and refused on submission.

## A chosen arity's parameter list (ATL-54, decision-15)

ps4-abi decision-39 lets a function entry carry `arity: {value: N, sources: [...]}`, the integer
arity a person chose within the measured bounds. The floor of those bounds is the one the function's
own code or a corroborated syscall number gives (atl-107.82, below). With it, the entry's `params` settle the float and
the stack ceilings as well, each 0, where every one of the N parameters has a `type` a source backs
and of the integer class: a pointer, or a scalar of the sizes table that is not a float (`int`,
`size_t`, `uint32_t`, ...). The stack count is settled at the parameters past the sixth (below). A `float`, a `double`, a `long double`, a structure or array passed by value,
a type the tool cannot size, a type no source backs, or an empty list settles neither. Nothing is
added to the file: the bounds follow the list, and the header's note and the evidence say they are
the chosen list's, not a measurement's.

A measured float floor or stack floor above 0 still contradicts such a list:
`fewer-floats-than-the-floor` or `fewer-stack-than-the-floor`, as before.

### A floor only FreeBSD's syscall table gives (atl-107.82)

Where a function makes a system call, the measurement may take a floor from the arity FreeBSD's
table gives for the same number. Sony reused some of the numbers, so such a floor holds only where
an export corroborates the number (ps4-abi decision-28, `kernel_table.syscalls[].corroborated_by`).
A choice is held to the floor without the uncorroborated part: `arity-outside-the-bounds`,
`fewer-than-the-floor`, the counts and the arguments the app offers, and the generator go by that one
floor (`names::floor_of`). Where the recorded floor is higher, the bounds say so: *floor 0 .. no
ceiling (FreeBSD's syscall table gives 4 for the same syscall number, and nothing corroborates it)*.
With no count chosen the list waits, as for any count the measurement leaves open.

### An arity above six (atl-107.57)

`arity.value` counts every integer argument. The first six are in rdi to r9; from the seventh on
each takes one eightbyte of the stack, as each `float` or `double` past the eighth does. A float
takes an xmm register and does not count towards the six, nor in `arity.value`.

The measured integer floor and ceiling count registers. An arity above six is accepted where no
integer ceiling below six is measured, up to six and the measured stack ceiling, and to 22 where no
stack ceiling is: six and the sixteen eightbytes the measurement watches. Its parameters are named
and typed as the others are, and nothing measures the class or the width of one on the stack.
`fewer-stack-than-the-floor` and `more-stack-than-the-ceiling` hold the list to the stack's bounds.
Where nothing measured the stack arguments, the number rests on the arity's source, and the header's
note and the evidence say so.

With more than six integer parameters a list that holds a `float` or a `double` settles the stack
count too; the float count then waits for the measurement, as in a shorter list.

## `void` over a measured write of rax (atl-107.55)

A return type is held to the width the measurement establishes (`returns-not-the-measured-width`).
A write of rax before a `ret` is not always a result: the stack protector loads its guard there.
`returns: void` over such a write is accepted where a source of kind `reading` or `model-reading`
backs `returns` and no measured caller reads rax after the call.

- The callers are every call site measured, the system modules' and each caller corpus's
  (`callers[].result_use`, `by: read`, a read as an address among them). One that reads rax keeps
  `void` refused whatever its source, also where the callers' widths tie and no width is
  established; the refusal names the call sites. A site that overwrites rax, returns with it unread
  or makes another call first reads nothing.
- ⚠ A function with no measured caller is accepted on the reading alone: nothing measured
  contradicts it.
- A function that returns SCE's error conversion (`0x80020000 | errno`) stays refused, since that
  value is measured to be its result: an errno-wrapper, a forwarder of shape `errno-return`, or a
  recorded `errno_conversion`.
- The measurement is not changed. The header's note and the evidence say that the `void` is a
  reading over a measured write, and the manual page that the function returns no value.

## A type wider than the measured write of rax (atl-107.81)

The run takes one path, so its last write of rax gives the width of an instruction on that path: a
function that returns NULL early and an address otherwise is measured at 32 bits (`xor eax, eax`).
A type wider than the write, up to 64 bits, is accepted by the same rule as `void`: a source of kind
`reading` or `model-reading` backs `returns`, no measured caller reads rax after the call, and the
function does not return SCE's error conversion. A width the callers' reads establish holds the type
whatever its source, and so does the written width for a narrower type.

- The header's note and the evidence say that the type is a reading, wider than the measured write;
  the manual page's RETURN VALUES states no width, and its EVIDENCE has the same sentences.
- A constant set bound to such a return is held to the width of the type read (`binding-not-the-base`).

Where nothing establishes a return width (the run ended in a fault, the callers only pass the
result on, or their reads tie), a type with a source of any kind is the person's sourced choice, as
for an argument's width: progress says its source beside `return width`, and the return type step is
done. With no caller measured the step waits for one.

## Ready on an unspecified declaration (ATL-54)

`ready: true` says the entry says what it can. Where the header declares the function with
unspecified arguments (`f()` in C, `f(...)` in C++: no `params`, nothing measured, or a list that
waits for exact arity), the mark is a fault. The generator's own verdict decides it. The other
elements a ready entry still misses (`ready-but-missing`) are listed and do not fail.

| code | when |
|---|---|
| `ready-but-unspecified` | an entry marked ready that the header declares with unspecified arguments |

## No argument: `params: []` from the app (ATL-76)

`params: []` declares `(void)` (ps4-abi decision-14). Nothing is added to the file: the list
carries no source of its own, its source is what settles the count at 0, the measured ceilings
(the integer, float and stack ceilings each 0), or a chosen `arity: {value: 0, sources: [...]}`.
An integer count measured 0 beside a float or stack ceiling above 0 that no floor meets is
not so settled: the argument count step is the person's, and the chosen 0 settles it (ATL-78
follow-up). The app writes it in one edit
(`Edit::NoArguments`) only where the count is so settled, and with the chosen 0 itself; it
takes it away again where another count is chosen or the choice is cleared, unless the
measurement says 0. check holds it to the measured bounds as any fixed list: below a floor it
is `fewer-than-the-floor`. Where the float or the stack ceiling is not measured 0, the chosen 0
settles both, as a person's reading that the function takes no argument of any kind (ATL-78,
decision-15 amended); a measured float or stack floor above 0 contradicts it
(`fewer-floats-than-the-floor`, `fewer-stack-than-the-floor`), and the app refuses the 0 naming
that floor. A measured 0 with no list chosen waits there (option D: an empty list with no arity
chosen settles neither).

## A variable list: `variadic: true` from the app (atl-107.83)

`variadic: true` writes the ellipsis after the entry's `params`, which are the fixed parameters
alone: `int32_t f(int32_t fd, int32_t cmd, ...)`. The prologue's verdict (ps4-abi ABI-6) decides
whether it may stand, and `params` must list one parameter at least. A chosen `arity` never stands
beside it. The measured floor counts the register save area too, so it does not bound `params`.
How many fixed parameters there are is therefore a reading, each with its source, and never measured,
which the header says. A function measured variadic may list them with neither a floor nor a ceiling
measured; a measured ceiling still holds them.

The app writes it in one edit (`Edit::Variadic`), always with its source, an item of the entry's
`sources` with `for: ["variadic"]`. The edit refuses a function with no
variadic verdict, or measured fixed, in check's words, and takes away a chosen arity and an empty
`params`; a source of another part may back `variadic` too only where the mark is there, so in one
batch the edit `variadic` is listed first. The other
codes below are the save's and the submission's. Once sourced, it settles the argument count: the
count, the float and the stack arguments past the list are the variable ones.

| code | when |
|---|---|
| `measured-variadic-declared-fixed` | `params` with no `variadic`, for a function measured variadic |
| `declared-variadic-measured-fixed` | `variadic: true` for a function measured fixed |
| `declared-variadic-unmeasured` | `variadic: true` where no verdict was measured |
| `variadic-without-params` | `variadic: true` with no `params`, or with `params: []` |
| `arity-of-a-variadic` | a chosen `arity` beside `variadic: true` |
| `params-without-arity` | `variadic: true` with `params`, for a function not measured variadic and with neither an integer floor nor a ceiling measured |

## An errno-wrapper's ERRORS, entry by entry (ATL-57, decision-17)

A function whose measurement records the errno-wrapper template (ps4-abi ABI-43) returns
`0x80020000 | errno` where FreeBSD sets errno. Its ERRORS may be carried from the FreeBSD page
matched to it entry by entry, in place of by paragraph: `errors` lists the entries chosen.

```yaml
  carry:
  - {"section": "ERRORS", "errors": ["EINVAL", "EFAULT#2"]}
```

| key | | |
|---|---|---|
| `errors` | in place of `paragraphs`, ERRORS only | the entries chosen of the page's ERRORS: an `.It` naming an error with `Er` at a tagged list's first depth, and its lines to the next. Each by its error, `EINVAL`; the second and later entries of one error on the page `EFAULT#2`, `EFAULT#3`. Each once, not empty |

The text is carried, transposed and marked as FreeBSD's as a paragraph is (ps4-abi decision-40).
The manual page writes each error such a function lists, carried or in its own `errors`, as its
constant in `orbis/kernel_error.h` and the value it returns, `ORBIS_KERNEL_ERROR_EINVAL
(0x80020016)`. A carry of such a function's ERRORS by `paragraphs` still reads, its errors written
so too; an edit writes it by `errors`.

What `check` refuses:

| code | when |
|---|---|
| `bad-carry` | `errors` on a section other than ERRORS, beside `paragraphs`, empty, or naming no entry's shape |
| `carry-errors-not-errno-wrapper` | ERRORS carried by `errors` on a function the measurement shows no errno-wrapper |
| `unknown-errno` | an errno-wrapper's error, carried or in its `errors` (a name or a value), that the pinned FreeBSD 11's `sys/sys/errno.h` does not define |
| `carry-error-gone` | an entry the matched page's ERRORS does not list |
| `carry-unknown-parameter` | an entry naming with `.Fa` a parameter the entry lacks |
| `errno-not-read` | an errno-wrapper lists an error, and no pinned tree's `sys/sys/errno.h` is read to hold it to |

## Constant sets in the header (ATL-59.23, decision-19)

ps4-abi decision-41's constant sets reach their library's header, in a section after the
prototypes, outside `extern "C"`: a set's FreeBSD family (`from`) by an `#include` of the header
it names as the tree installs it (`sys/sys/time.h` is `<sys/time.h>`), never copied; each of its
`values` as a `#define` of its `name`, with the sources the value records. Nothing is added to the
file. Because a name of one's own then stands beside FreeBSD's headers, check refuses one that a
pinned tree's headers already define, a function-like macro included, among the headers each tree
installs at the top of `sys/sys/`, `sys/amd64/include/`, `sys/x86/include/` and `include/`:

| code | when |
|---|---|
| `freebsd-name` | a value's `name` that a pinned FreeBSD header `#define`s |

A family may give one number two names (`MAP_PRIVATE` and `MAP_COPY`) where its header says that they
are one constant: the body of one `#define` is the other name, or its comment calls it a synonym,
an alias or a name for the other (`O_SYNC`, "POSIX synonym for O_FSYNC"). Both are then names of the
set. The C shows the one that the header defines first, and the pages list the others after it. Two
names of one number that the header does not join are refused (`value-twice`), because the prefix may
hold two families: `PTHREAD_CANCEL_ENABLE` and `PTHREAD_CANCEL_DEFERRED` are both 0. A longer prefix
helps only where it has every value of the family that is needed and none of the other, which no
prefix has here: `PTHREAD_CANCEL_D` is accepted, and holds one value of each. The other way is a set
of one's own values, with names that are not FreeBSD's (`SCE_PTHREAD_CANCEL_ENABLE`). A person's
value never repeats a number of the set.

## A constant set is a type (ATL-80, decision-24)

A set's name is a type. The header writes `typedef <base> <set>;` before the structures and the
prototypes, in a section of its own (`/* --- types */`, inside `extern "C"`), and its values as
`#define`s after the prototypes as above; no C `enum`. A set whose name a pinned FreeBSD tree's
headers declare as a type (`clockid_t`) is that header's: no typedef of ours.

- **`base`**, a key of `constants:`, is the type the typedef names: one of `int8_t`, `uint8_t`,
  `int16_t`, `uint16_t`, `int32_t`, `uint32_t`, `int64_t`, `uint64_t`. A set without it is read as
  the width every place it is bound to measures where they agree, signed for an `enum` or a set
  naming a negative value, unsigned for `flags`: a parameter (the width its integer register is
  used at), a return (the width it is established at), by a binding of the parameter, of the
  return or of a type, or by spelling the set's name. A field is held by its structure's rules, its
  type sized by the base; a libc function's parameter is measured by no record of the file.
- **A field's set may be read in another image** (atl-107.96): the source of a value of such a set
  may have as its `image` a library that imports a function taking the structure, with `at` and
  `insn` the instruction there that compares the field with the value. The entry has no key for it:
  the field and the functions follow from the file, and check holds them each time. A `reading`
  that the tool could not follow is evidence as any other: the header and the manual say nothing of
  it, and the save, the review and check (`pending: reading-not-followed`) say that the tool did not
  verify it. An image that is not among the firmware's system libraries in the store is refused as
  `reading-image-mismatch`, a misspelt name as one that only the other platform has. Where the store
  has none of the firmware's libraries, the source is `reading-not-verified`, as everywhere.
  Such a source proves the value under assumptions that nothing checks:
  - Code that is not read keeps no address of the structure for later.
  - A write through a pointer that nothing ties to the structure does not reach it. For a function
    that has the structure of an argument filled, a caller in the image ties it: one that has the
    structure in its own frame, and shows where the address goes. Read without such a caller, the
    structure may be anywhere but in the function's own frame. A write then ends the field if it goes
    through another argument, to the image's or a thread's own data, or to an address out of memory,
    and so does a call that is not read.
  - The direction flag is clear at the start of every function and after every call, as the ABI says.
  - A function writes to the frame of its caller only through a pointer, and does not read a register
    that it must keep for its caller.
  - Where a function has the structure in its own frame, one way from the import to the instruction
    is enough. On another way the function may set the whole field to zero itself, which leaves
    nothing that a test can find; the comparison of the field with zero is refused then. Any other
    write counts on every way: of another value or a part of the field, one in a function that it
    calls, and one in code that is not read.
  - The import writes the field on every call. A mark that the function sets before the call and tests
    after it is taken for a value of the import's.

  **A jump that is not followed ends the proof** in its function, for the instructions behind it are
  not seen to be led to: the cases of a switch through a jump table. It does not where three
  things together show that the jump leaves. The function opened a frame on every way to it and closed
  it again. The target is a pointer loaded whole from a place that no index chose: a fixed address, or
  a constant distance into what an argument or another such pointer points to. And the ways that are
  seen lead to every instruction of the function. A jump to an import by its name leaves too. The tool
  does not read a jump table here, so a test in a function with one is `field-not-followed`, and so is
  a test in a function that never opens a frame and ends in a call through a pointer. One jump that
  stays would not be noticed: a computed `goto` to a label that an object keeps, in a function that has
  closed its frame before it, where other ways lead to each of the labels too.

| code | when |
|---|---|
| `field-functions-not-imported` | the image imports no function that takes the structure of a field with the set |
| `field-value-mismatch` | the instruction compares the field with another number |
| `field-not-compared` | the instruction compares something else, or nothing with a number |
| `field-not-followed` | a model's reading, where the tool cannot follow the structure to the instruction |

- **A value's source shows its number** (atl-107.93). The instruction that a value cites names the
  number of the value, for what has the set as its type: an argument, what a pointer argument points
  to, a field, or what the function returns. These do:
  - a compare that asks for equal. `test x, x` and `cmp x, 0` show 0. Arithmetic on the value before
    it counts (`lea eax, [rdi-3]`, `cmp eax, 1` names 4), and so do `sub` and `dec` before a jump for
    equal. `cmp x, 1` with a jump for below shows 0, the only number below 1;
  - a compare behind a mask, `and eax, 0x30` and `cmp eax, 0x20`, for the number that has no bit
    outside the mask. For one that has, the compare is no proof, and no fault either. The mask itself
    names no number where it has more than one bit, also where a jump asks whether any is set. What a
    compiler makes of `(x & 0x300) == 0x300` by `not`, `test` and `je` is not read either, though it
    asks for all of them;
  - a test of exactly the one bit of the number, also by `bt`; for a set of flags also the sign bit, by
    a jump for negative. For an enum such a jump is the usual test for an error, and names none;
  - `bt mask, x`, or the `mov` that makes the constant mask, for a number whose bit is set in it, where
    `x` is the value itself and the number is less than the bits of the register;
  - the jump of a switch, or the load of an entry of a table, for an index below the bound that the code
    asked for, where the table does not send it where it sends every other number. A switch may be made a
    table of values: a number whose entry is what every other number gets has no case there. The
    values may be addresses that the loader fills in, as those of texts. Where they are floating
    point or another module's addresses, or what every other number gets is not found, that cannot be
    told, and the load shows none. The segment that the table lies in does not matter;
  - the `lea` of a table that the code searches for the value, for each row that it compares;
  - the bytes of rows of a table, for the numbers that the code compares the value with or returns.
    A column beside them, or a row that the code does not step to, shows none;
  - an instruction that makes the number (`mov ebx, 1`, `xor eax, eax`, `or`, `sete`), where it
    reaches the return, the place pointed to, or an argument with the set of a function that is
    called, unchanged but for its width. `mov eax, 5` with `add eax, edi` behind it names none. Nor
    does the `mov eax, ebx` that copies it.

  A number is compared in the width of the operand and with the sign of the base: 0xffffffff is -1 in an
  `int32_t`. **A range shows no number**: `cmp x, 2` with a jump above says neither 2 nor 1. The
  instruction may be in a function that the one with the set calls directly, where the value is
  followed into it. One way on which the value arrives is enough, whatever other ways put in its
  register. For the set of a return a compare shows nothing. A number may also be cited from a run on
  a console that shows it ([below](#the-number-of-a-constant-by-a-run-atl-107119)), and then no
  instruction is asked for it. A new value from a model that is
  not shown is refused, also where the instruction has the number and the value is not followed to it;
  a recorded one is pending, one line for each set. A person's reading is
  taken as it is, and check says that the tool did not verify it. A source in another image is held
  by the field's rule above, and a family's values are its header's.

| code | when |
|---|---|
| `number-mismatch` | the instruction that a model's value cites names another number |
| `number-not-shown` | pending: it names none, or the value is not followed to it |

- **Sized by its base**: wherever names/ spells a type (a parameter's, a field's, what a function
  returns) the set's name is an integer of its base's size, passed in an integer register.
- **A binding to a type reaches what a function returns**: a return of a type a set is bound to,
  or spelling the set's name, reads the set's names in the C and in decomp's enum, as a parameter
  of that type does. `returns: true` bindings still read. A set's own name is bound to it with no
  binding names/ holds. A binding to a type is to something where a return alone spells it.
- decomp is told each set as an enum of its base's size and sign (ATL-90), a set of no base as
  an `int`'s (4 bytes, signed), in the saved state the image is loaded from (decomp's own
  `parse line enum` makes every enum 8 bytes). A value returned, assigned or compared as the set's
  type reads by its name with no cast to the base; a set of `flags` combines its names where
  decomp shows an OR, and a value no name has stays a number, also where decomp spells it as an
  OR of an `enum`'s members. The header is unchanged: a typedef of the base and `#define`s.

- **What callers pass is read as the base reads it** (atl-107.88). `call_constants` records the
  register at the call, and `0x80002200` in it is 0x80002200 to a set of `uint32_t` and -0x7fffde00
  to one of `int32_t`. A gap is the number a value of the set takes, in every view, in the C and in
  the step that asks for a name; a `#define` of FreeBSD's is held in the base too, unless it is wider
  than the base: then it names nothing. A set with no base names a register by its 64 bits or by
  its low 32 with their sign. What it does not name, and a value with no set, is read by the
  parameter's own type where that is a standard integer, else, with no set, as the base proposed for
  one takes it. A number above 0x7fffffffffffffff (a `uint64_t`'s) has no value in names/: the step of its
  argument stays open and says so.

| code | when |
|---|---|
| `bad-set` | a `base` that is no fixed-width integer of the list |
| `set-without-base` | no `base`, and no pinned FreeBSD header declares its name |
| `binding-not-the-base` | a binding that reaches a parameter used at more bits than the base, or a return established at another width |
| `set-name-taken` | a set named as a standard type (`int32_t`) or a structure of the file |

A place spelling the set's name is held by its type's own rules (`type-narrower-than-the-measured-width`,
`returns-not-the-measured-width`), the type sized by the base. Every edit of the app that makes a
set writes its base (a set of one's own made without one is refused, at `base`), and
`Edit::ConstantBase` changes it after, held to the bindings as `check` holds them; the source it
rests on is recorded among the set's `sources`, `for: ["base"]`, in place of an earlier base's.
`Edit::ConstantRename` renames a set wherever names/ spells it, in one edit: its entry, its
bindings and a binding to its type, and every `returns`, parameter `type` and field `type` naming
it (a pointer to it included); the sources stay as they are, and the new name is held to the
codes above (`set-name-taken`, `set-twice`, `bad-set`). A set whose name a pinned FreeBSD header
declares is not renamed. `Edit::ConstantValue` with `was` changes a value of the person's in place
(its entry keeps its place in `values`), held to the rules of a row and to the set's other values.

## What a function returns (decision-18)

A structure's `measured` may name a **return layout**, `<library>:<nid>:ret`, as it names an
argument's, `<library>:<nid>:arg<N>`. measured/ records one where an export's last writer of rax
before a return is an `lea` of an address of the image's own data that a candidate range of module
state holds: the layout of that range from the returned pointer on, built from every access of
every function of the image to it, by its offset from the pointer (`from: {"function_nid": ...,
"ret": true}`, `handed_out`: the address, the `lea`, the function and the range). The globals scan
reads no stored value, so a write's `zero` is `null` there. A structure bound to it is held to it
by the same rules as to an argument's layout: fields where an access began, every byte of a named
field touched, the size the write extent. **Move it to Structures** (Module state) binds the
structure of the image laid where the pointer points to it, under its name and with its source,
proposes its fields' names and types with theirs, and writes the function's `returns` as a pointer
to it, the measurement its source.

## Where a field begins, and what the code was read doing (atl-107.87)

A structure's fields are held to the layouts it binds: a named field begins where an access began,
every byte of it was touched, and the fields end at the size. Two kinds of measurement say so
alike: what a run saw, and what the code was read doing through the same argument
(`reach.json`, [measure.md](measure.md#what-the-code-reaches-through-each-argument)). One rule
(`atlas_choices::reach`) lays the reading beside the run for the editor, a submission, `check`, a
review, the header and the site:

- **An exact access** of the reading begins a field and touches its bytes as a run's does. Where
  both have the instruction, the run's record stands.
- **A piece of a copy** ([`copies`](measure.md#what-the-code-reaches-through-each-argument), by
  `moves`) touches its bytes and begins no field, but for the one the copy starts with. A compiler
  copies an object with loads as wide as its registers, and lets the last one overlap the one before:
  where such a load begins says nothing of the fields. Another access that begins there does. It
  holds for the reading alone: an access a run saw begins a field as before. A copy of an element of
  an array, whose pieces have `steps`, is one alike (atl-107.100); it gives no size. ⚠ Such a piece
  does begin a field where an array inside the element begins: another access goes from there on by
  a step as long as it is wide, 8 bytes at most (`mov [rdi+rcx*2], ax`). An unrolled loop has one
  such access for each value of a turn, and only the first of them is a start: none is where another
  of the same width and step lies one value before it.
  What this does not show, or shows wrong:
  - two neighbouring arrays that one loop fills read as one (owner, 2026-12-31). The loop's pieces
    run over the edge between them, and only an access that goes on from the second one's start by
    its own width would show it, so no field begins there by this reading;
  - an array of bytes shows no start: a step of 1 is any place at all, so the reading lists no
    access for it, and what it says is that an index was lost;
  - nor does an array of structures inside the element: its values are as far apart as the inner
    structure is long, and not as they are wide;
  - where the loop's first access is `a[j + 3]` or `a[j - 1]`, the place shown is that one and not
    the array's start, whatever else of the array the code reads: a loop that reads `a[0]` before it
    and begins at `a[1]` shows a field at `a[1]`, and one that goes over `a[j - 1]` and `a[j]` shows
    none at the array's start. No access tells which it is;
  - an array right after another of the same width shows no start where the loop over the other has
    an access of its last value: four values, and a loop unrolled four times;
  - nor does an array shown only by accesses wider than 8 bytes, several values at once.
- **A read of the library's own copy** ([`own_copy`](measure.md#the-librarys-own-copy),
  atl-107.99) begins a field and touches its bytes at the place they were copied from, as a read through
  the argument does. Every text names the instruction that reads the copy and those that made it:
  "read in the code at 0x210 (fn_200), of the library's own copy of the structure, copied at 0x110 and
  0x118". The text says too that the read may be on a way that no run takes, for the reading follows
  ways that [exclude each other](measure.md#the-librarys-own-copy). It gives no size; one that goes past a size the reading would give refuses that size, as an
  access does.
- **An element of an array** (an access with `steps`) counts only where every step is at least the
  structure's size and the access begins in the first element or the one before it. It is then at
  one offset of the structure, whatever the index is. A smaller step is an array inside the
  structure: it is shown, and begins nothing.
- **The size** by a run stays the size of an entry laid out by it. The reading gives one, alone or a
  larger one beside the run's, in two ways, and says which. Each is a lower bound:
  - *by its writes*, only where the pointer was followed completely (nothing `lost`, and nothing
    `handed` to an import), no access has an index, and the writes reach at least as far as every
    read: "at least N bytes, by the writes read in the code";
  - *by a copy* (owner, 2026-12-29), whether or not the pointer was followed completely: "the
    library copies 0x60 bytes". The copy ([`copies`](measure.md#what-the-code-reaches-through-each-argument),
    `access` `read`) begins at the pointer, and is a string instruction or moves of at least two
    pieces. One piece may be an array the structure begins with, and so may what a call of `memcpy`
    copies: neither gives a size. Every such copy of the layouts bound is as long, and no access of
    a run or of the reading goes past it: else none is taken, and `copies-give-no-size` names the
    two that disagree. An array of 32 bytes or more in front of fields the code never touches, or
    touches only in code that was not followed, would look the same, which is why the size is a lower
    bound. Where the pointer was not followed completely, the size says so, in the header too, and
    names what was not followed.

  How far the code reads gives no size. The entry's fields say by their end which size it was laid
  out by. Beside a console's exact size the reading gives none.
- **The size by a length the library hands on** (atl-107.95). The code may pass the pointer on with a
  constant number, as the two halves of a pair on its stack
  ([`lengths`](measure.md#what-the-code-reaches-through-each-argument)). That it does is measured;
  that the number is the length is somebody's reading, so nothing proposes it as a size. A source of
  the structure's entry gives it, `for: ["size"]`, of kind `reading` or `model-reading`, at the
  instruction that sets the number:

  ```yaml
  sources:
  - for: ["size"]
    kind: "reading"
    image: "libSceExample.sprx"
    at: "0x4b73"
  ```

  `check` and the edit gate hold it to the code. `length-gives-no-size`: the instruction sets no
  constant that is handed on with the pointer to the structure's start, or two different numbers are
  handed on with it, or something known of the structure says another size: an access or a copy that
  goes past the length, a number handed on with an address inside the structure that, counted from
  there, goes past it (16 bytes at the start and 32 from byte 16 on are a header and its body, or two
  elements), a run's extent longer than it, a console's exact size or a copy of the whole that differs.
  What ends inside the length says nothing against it. `size-not-the-length`: the fields end elsewhere.
  `size-not-aligned`, of any size: a field's alignment makes the C structure longer than its fields.
  Where the size is measured, the field can be given as bytes (`uint8_t[8]`), which no compiler pads.
  `opaque-with-a-size`: an opaque structure has no size. Any other kind of source for `size` is a
  `bad-source`. The header, the review and the Structures view word it "the library hands on 0x10
  bytes with the pointer", and say that the number being the length is the cited reading. It gives a
  size and no field: where one begins stays with the rules above.
- **A layout no run measured** has the key a run's would have, `<library>:<nid>:arg<N>`, so a run
  that comes later lands on it. A structure the code reads, and
  neither writes as far nor copies whole, has no size, and stays `opaque`.
- **`reading-contradicts-measured`**: a run saw an instruction at an offset where the reading does
  not have it. The refusal names both, and neither is taken.

Everything that shows such an access says that it was read in the code, at which instruction and
through which calls, and that no run saw it. A platform's comparison and a variant's `when` compare
runs alone.

### A clear

A clear is the evidence of an extent: it begins no field, and it may cross the fields of a pinned
FreeBSD header. A store is a clear where it

- stores zero and is wider than 8 bytes, whatever it lies over (ps4-abi decision-21), or
- stores one repeated byte (zero, or -1, or any other) and is wider than **each** field it overlaps,
  filler among them (owner, 2026-12-29), and covers each of them whole.

So an 8-byte store of zero over two 4-byte fields begins neither, and over one 8-byte field it
begins it. A store as wide as a field it overlaps, one that begins or ends inside a field, and one of
unequal bytes, are held as every other access. The rule is `atlas_choices::names::is_clear`, the same
for names/ and annotations/.

## Padding's name (decision-18)

`pad_` followed by a field's offset in hex (`pad_34` at byte 52) is a mechanical name, like
`field<offset>` and `unmeasured<offset>`: a measurement may back it. `pad_` and any other offset
is a person's name and needs a source of a person's kind.

## An entry taken from the other platform (ATL-66.7, decision-20)

An entry taken from the other platform in one step (`Edit::Take`) is written whole: the other
platform's entry as it applies at that platform's declared version, every key but `ready`,
`note`, `when` and `from`, its sources as they were, and `from` naming the platform it was
taken from: `from: "ps4"` in `names/ps5/<lib>.yaml`, its mirror `from: "ps5"` in
`names/<lib>.yaml`. The structures bound to the function that this platform has no entry of are
taken with it, written the same way. Being whole, the entry is checked as any entry is, against
this platform's measurement; `from` records where it came from and takes nothing at check time,
on either platform: `check` fills a PS5 entry from no PS4 entry (decision-20 settled after ATL-66,
ATL-70; ps4-abi decision-29 §2b's reading and its `--ps4-names` are gone).

**A take is a copy** (ATL-70). A later change of the other platform's entry never reaches this one
by itself. An entry that names `from` is the copy as it was taken: an edit made in orbatlas that
changes a part a take writes (any key but `ready`, `note` and `when`) drops `from`, the entry
this platform's own from then on. Where an entry naming `from` is no longer what a take of the
other platform's entry writes now (the entry, or the structures taken with it), the other
platform's entry changed since it was taken, and the step card offers to take it again. No key
records the moment of the take: an entry is compared part by part with the other platform's, so an
entry taken before ATL-70 is read the same way. An entry edited by hand outside orbatlas that keeps
its `from` reads as changed on the other side.

An entry taken *there* from this side (ATL-73) is written the same way into the other platform's
file, `from` naming this platform. Where the other platform measures every fact the same and the
entry is ready here, it is written `ready: true` there too: the person's click is that platform's
judgement in this case alone (decision-20).
A take, either way, is refused while the entry's `see_also` names a function the platform it is
written to does not declare yet: that function is taken there first (decision-20).

| code | when |
|---|---|
| `bad-from` | a `from` that names no platform, or the file's own (a PS4 file's `"ps4"`, a PS5 file's `"ps5"`); it replaces `from-outside-ps5` |

## A function's note: the person's own

A function entry's `note` (ps4-abi's schema has it: optional text) is the person's own reminder
about the function: what to come back to, and why. orbatlas writes it as one edit (`Edit::Note`,
at any step and on a ready entry), keeps its lines as typed, the trailing blank ones dropped, and
removes the key where it is emptied. It claims nothing, so it takes no source, and no generator
reads it: no header, manual page or site carries it. Writing it changes no other key: `ready`,
`when` and `from` stay, and a take neither writes it nor drops `from` for it (above).
`atlas-cli notes` lists every function with one.

## A text no generated file may publish (atl-107.97)

`check`, an edit, a submission (its dry run too) and a save refuse a text that the generator would
refuse later, or that a page may not say: `not-publishable`. The message names the text and its
entry, quotes the words, says what they are and what to write instead. The rules are
`atlas_choices::published`, one implementation for the texts here and for the files atlas-generate
writes (the site's filter, and the test over every manual page). `generate`, `manuals` and `site`
hold names/ to check first, so they refuse the text by the same message.

| refused | in | write instead |
|---|---|---|
| a listing's line (`149e0 push rbp`) | every published text | what the code does, in words |
| a decompiler's name (`uVar3`, `param_2`, `local_18`, `FUN_00101a20`) | every published text, every name and type | the parameter's name, `the first argument` |
| eight or more two-digit numbers in a row (`0x39, 0x80, 0x82, ...`) | every published text | `0x39, and 0x80 to 0x87`, or a constant set |
| four or more bytes in a row written with `\x` (`\x7f\x45\x4c\x46`) | every published text | a number, or what the bytes are |
| a path of a host (`/Users/...`, `/home/...`, `/tmp/...`) | every published text | the file's name |
| a raw log's line (`09:41:07.512 <118>...`) | every published text | what the line tells |
| eight words in a row of a FreeBSD page the library refers to | every published text | words of one's own, or `carry` |
| a task or a decision (`ABI-43`, `decision-24`) | a page's sections | nothing |
| `method`, but not after a word that says which method it is (`compression method`, `sort method`, `virtual method`, `input method`), and not in an HTTP library | a page's sections | `way`, `mode`, or the word that says which |
| `at 0x98`, `address 0x98` | a page's sections | `offset 0x98`, `the value 0x98` |
| the function's NID | a page's sections | the function's name |
| a console run's name | a page's sections | nothing |
| `firmware 11.00` | a page's sections | `SDK 11.00`, or a `when` on the entry |
| `,` `:` `;` `?` `!` `]` `\|` or an ellipsis character at the end of the first sentence | a function's `doc` | a full stop |

The texts of a page's sections are a function's `doc` and `returns_doc`, a parameter's `doc` and an
error's `text` (where `at 0x80B80002` is a value, not an address). The other published texts are
the `note` of a parameter and of a field and every source as the header and the evidence write it
(a constant's text in the header is its sources): they say how a fact was learned on purpose, so
only the first seven rows hold them. The names are those of a parameter, a field, a structure, a
set, a constant and an object, and the types those of a parameter, a field, an object and a return:
only the row of the decompiler's names holds them, with `fn_101a20`, a function's address for its
name, which the evidence may say. The words that say which method it is are a list,
`atlas_choices::published::learned::NAMED_METHODS`. The first sentence of a `doc` is the one line of
the manual page, and mandoc's lint refuses punctuation at its end. Nothing publishes the `note` of a function, a structure, a set
or a constant, a model's `insn`, or anything of annotations/, and none of them is held.

The FreeBSD pages are those that the library's own manual pages refer to, in every pinned tree: the
page that the measurement or a person matches a function to, each page of a `see_also`, and each
page that a carried section names. `atlas_choices::published::pages` says which they are, for the
texts here and for the site. A function of ours in section 3 is no FreeBSD page, and a section
carried may be published. A file needs no key for it: the pinned trees are read where some text has
eight words. Where they are not fetched, `check` says that the texts are not held to them
(`pending`), and a file with a `see_also`, a `freebsd_page` or a `carry` is refused as before.

`check`, `generate`, `manuals`, `site` and a person's save hold the whole file. An edit is refused
for a text that it makes wrong, and a submission for the texts that it changes: where two functions
of one file have such a text, each is repaired by its own submission.

Three things only the generator sees, and still refuses itself: words that come together from two
texts, the words of a FreeBSD page that only another library's functions refer to, and a path of its
own host outside the roots above.

## A source read in a caller corpus (ATL-84)

A `reading` or a `call-site` source may name a **caller corpus** of the store, `corpus`, when the
code it points at is a title's or Sony's application (a line of a caller's code read from the code
view's Call sites), not the library's own image:

```yaml
{"for": ["doc"], "kind": "reading", "corpus": "cusa-05952", "image": "eboot.bin", "at": "0xa64c8a"}
```

| key | | |
|---|---|---|
| `corpus` | optional, on `reading` and `call-site` only | the corpus's id as the store files it (`<store>/<platform>/callers/<id>`): `cusa-<title>` for a retail title, `npxs` for Sony's applications |
| `image` | required | the image's path below the corpus's root, as the measurement names it (`eboot.bin`, `NPXS20001/eboot.bin`, `sce_module/libc.prx`) |
| `at` | required | the address in that image, load base 0, as the code view and measured/<platform>/callers/ give it |

Nothing of the title's code is written: the corpus's id, the image's name and the address are
what `measured/<platform>/callers/` already holds. A source without `corpus` is in the library's own image, as
before. Typed (the TUI's, or a commit's next line), its image is `corpus:<id>/<image>`, as the
code view names a corpus image: `reading corpus:cusa-05952/eboot.bin 0xa64c8a`. A header's source
line says it: `doc: reading eboot.bin 0xa64c8a in corpus cusa-05952`.

The file's own check holds its shape (`bad-source`: a corpus on another kind, an id that is no
directory's name, an image above the corpus's root). `check` holds it to the store, the one it is
given (`--store <dir>`), else the one it locates (`$ORBATLAS_STORE`, else the configuration's
`store`), as `atlas-cli store` does; `--no-store` leaves it out. An annotations file's sources are
held alike.

| code | when |
|---|---|
| `unknown-corpus` | the store holds no corpus of that id (no directory of `<store>/<platform>/callers`) |
| `image-not-in-corpus` | the image is none of the corpus's images, as the caller sweep lists them |
| `address-not-in-code` | the address lies in no executable segment of the image |
| `corpus-source-not-verified` | pending, not a contradiction: no store is read (or the image does not read), so the source is neither passed nor refused, and `check` says so for each |

The app holds a pick to the same store before anything is written: the source form refuses it on
its field (`corpus`, `image`, `at`), as `check` would.

## An error code's name in Sony's image (decision-25)

A function's `errors` (ps4-abi decision-33: `{"code", "text"}` each, the person's list) may name a
code by Sony's own name for it, read from the enum `ErrorCode` of the shell's assembly in the
person's store (PS4 `system/common/lib/Sce.Vsh.dll.sprx`, PS5 `system_ex/common_ex/lib`; the
table and its precedence are `atlas_choices::error_codes`, ATL-90). The list stays the person's:
the errors step and the return type step propose the name of each code the measurement shows the
function returning (ATL-86's `returned_values`) or the list holds, and the person takes each one, or a
model does in a submission (below); nothing is written without that.

```yaml
  errors:
  - {"code": "0x80B80002", "name": "SCE_COMMON_DIALOG_ERROR_ALREADY_SYSTEM_INITIALIZED", "text": "The common dialog is initialised already.", "sources": [{"for": ["name"], "kind": "sony-name", "image": "system/common/lib/Sce.Vsh.dll.sprx", "platform": "ps4", "firmware": "11.00", "value": "0x80B80002", "enum": "Sce.Vsh.Common.ErrorCode"}]}
```

| key of an error | | |
|---|---|---|
| `code` | required | as before; a named error's is its value, `0x` and at most 8 hex digits |
| `text` | required, optional where `name` is given | the person's line of what it means |
| `name` | optional | a C identifier: Sony's name, or a reading-backed name for a code absent from Sony's table |
| `sources` | required with `name` | the error's own sources: `for: ["name"]` a `sony-name` source or, for a code absent from the table, a `reading` or `model-reading`, and `for: ["code"]` one that ties the code to the function where the list's own source does not (a code taken from the measurement: a `reading` of the instruction that sets it) |

A new source kind, `sony-name`: a name in Sony's image. Anyone with their own dump reads the same.

| key | | |
|---|---|---|
| `image` | required | the assembly, by its path below the firmware's directory of the store |
| `platform` | required | `ps4` or `ps5`, the file's own |
| `firmware` | required | the firmware the assembly is of: its name in the store, `11.00`, and no path |
| `value` | required | the code, `0x80B80002`: the error's own |
| `enum` | required | the enum the name is a member of, `Sce.Vsh.Common.ErrorCode` |
| `model` | where a model took the name | the model's id; a source without it was taken by a person |

It backs an error's `name` alone. Under decision-25's ATL-58 amendment, a code absent from
Sony's table may instead have a name backed by a `reading` or `model-reading` source, with
its image and the instruction address of the C line read (and the model and instruction for a
model's source). Where Sony's table holds the code, only its Sony
name and `sony-name` provenance are allowed; another name is refused with Sony's name in the
message. The header carries the reading provenance. With no table available, check reports
the absence as unverified. An error's `code` is
backed by a source of the kinds a list's is (a reading, a console run, a FreeBSD line, a Sony
string); the list needs the entry's own `errors` source only where an error has no such source of
its own. In words it is `sony-name <image> <platform> <firmware> <value> <enum>`, then
`taken by <model>` where a model took it; the source form
does not offer it: the errors step's proposal writes it.

**A model may take a name of Sony's image** (decision-25 as amended on 2026-12-31, atl-107.111), in a
submission, with its id as the source's `model`:

- the code stands in that function's `errors` already, or the submission adds it with a source of its
  own (`for: ["code"]`). The name alone ties no code to a function;
- the platform is the entry's own, and the name, `enum` and `image` are those of the store's table at
  the source's `firmware`, read when the submission is made. Where no store is read, or the store has
  no table of that firmware, the submission is refused; it is not left `error-name-not-verified`;
- a name a person gave (a source without `model`) is neither replaced nor removed.

`model` changes nothing in what the source says of the image, so the same dump still shows it. The
header, the review and the evidence say `taken by <model>`, and `check` prints how many names of a
file each model took. The header writes a name once, so where not all who took it on the library's
functions are the same it says `taken by several`. Merging the pull request is the owner's acceptance. A file written before the
key existed reads unchanged. A source of another kind that has no `model` of its own may not carry
one (`bad-source`).

The library's header then defines each name once, `#define NAME 0x80b80002`, after the prototypes
and outside `extern "C"`, its functions and its source on its line; the manual page's ERRORS lists
the code by name and value, `SCE_..._INITIALIZED (0x80b80002)`, and the site shows that page.
Only the codes an entry holds with a name: never Sony's table. Each platform's file names a code by
its own platform's image; where the other platform's image names the value otherwise, the step's
proposal says so, and each header writes its own. No display code (CE-…) is written.

What `check` refuses, the file alone:

| code | when |
|---|---|
| `bad-doc` | a `name` that is no C identifier, a named error whose code is no value, an error with neither `name` nor `text` |
| `bad-source` | a `sony-name` source backing anything but an error's name, an error's name backed by a kind other than sony-name, reading or model-reading, its `value` not the error's code, its `platform` none of ps4, ps5, its `firmware` a path and no name (`11.00/`, `../../ps5/firmware/13.60`), a `model` that is no text |
| `missing-source` | a name with no complete `sony-name`, `reading` or `model-reading` source, a list no source backs and an error with no tie of its own |
| `error-name-conflict` | a name another function of the library gives another value, a value it names otherwise, or a name the header writes already (a set, a set's value, a function, a structure) |
| `freebsd-name` | a name a pinned FreeBSD header `#define`s |

And held to the store (`--store <dir>`, else `$ORBATLAS_STORE` or the configuration's; `--no-store`
leaves it out), as a source read in a caller corpus is:

| code | when |
|---|---|
| `error-name-not-sonys` | the store's table at the source's platform and firmware names the value otherwise, or from another enum or assembly; a reading-backed name names a code held by any measured firmware's table on this platform |
| `error-code-not-in-image` | the table names the value nowhere |
| `error-name-other-platform` | the source's platform is not the file's |
| `error-name-not-verified` | pending, not a contradiction: no store is read, or it holds no assembly of that firmware, and the name is neither passed nor refused |

## The name of a constant in the system's own files (decision-25)

A value of a set (`constants:`) may take its name from a constant in one of the system's own files,
a .NET assembly of the firmware (PS4 `system/common/lib`, PS5 `system_ex/common_ex/lib`, each
`*.dll.sprx`). The value then has a second source, of the kind `sony-constant`, for its `name` alone:

```yaml
  values:
  - {"value": 255, "name": "SCE_TINY_USER_ID_SYSTEM", "sources": [{"for": ["value"], "kind": "reading", "image": "libSceTiny.sprx", "at": "0x640"}, {"for": ["name"], "kind": "sony-constant", "image": "system/common/lib/Sce.Tiny.dll.sprx", "platform": "ps4", "firmware": "11.00", "type": "Sce.Tiny.Users", "field": "UserIdSystem", "value": "0xFF", "integer": "int32_t"}]}
```

| key | | |
|---|---|---|
| `image` | required | the file, by its path below the firmware's directory of the store |
| `platform` | required | `ps4` or `ps5`, the names file's own |
| `firmware` | required | the firmware's name in the store, `11.00`, and no path: one that the names file is measured at |
| `type` | required | the type with its namespace and the types around it, `Sce.Tiny.Outer/Inner` |
| `field` | required | the field that is the constant |
| `value` | required | the number there, by its bits: `0xFF`, and `0xFFFFFFFF` for a -1 of 4 bytes |
| `integer` | required | the type of the integer there, `int8_t` to `uint64_t`, which says what number the bits are |
| `model` | where a model took the name | the model's id |

- The number of the value keeps its own source: a `reading` or a `model-reading` of native code for
  its `value`, or a `model-run` ([below](#the-number-of-a-constant-by-a-run-atl-107119)). The constant's number is no proof of it: the two can differ, and then the value has a
  `note` that says why it is the same constant, and the header has the value, with the other number
  in its comment.
- The two numbers are compared as the types read them: `0xFF` is -1 only in one signed byte, and is 255
  everywhere else. In 4 and 8 bytes a negative number and the unsigned one
  of the same bits are equal, as in C.
- A field whose name begins with `SCE_` gives the name, letter for letter. Any other name is no name
  for C, so the value's name is our spelling of it. The header, the review and the evidence say
  `spelling ours`, and `taken by <model>` where a model took it.
- The source is optional. A name without it is the person's or the model's own choice, and the review
  says `chosen by the model` in `name_from`.
- The name of an error code is taken for an error of a function ([above](#an-error-codes-name-in-sonys-image-decision-25)),
  and no value of a set takes it. In a type of any name, an error code is a constant whose name
  the error codes' table of that firmware has; or whose number it has, where the name does not begin
  with `SCE_`; or whose name begins with `SCE_` and has `_ERROR`, where the number has the top bit of
  32 set.
- In words it is `sony-constant <image> <platform> <firmware> <type> <field> <value> <integer>`. The
  source form does not offer it. A submission gives it as the `name_source` of a value
  ([mcp.md](mcp.md#names-of-constants)); in the family panel a value edited in place keeps it while
  its name stays.

What `check` refuses, the file alone:

| code | when |
|---|---|
| `bad-source` | a key that is missing, a `platform`, a `value` or an `integer` that is none, an `integer` too small for its `value`, a second such source, one that backs anything but the name of a set's value, a `firmware` that is a path |
| `missing-source` | the number has no `reading`, `model-reading` or `model-run` of its own |
| `constant-not-sonys` | the type's first namespace is not `Sce` and the field does not begin with `SCE_` |
| `constant-error-code` | the constant has the form of an error code |
| `constant-name-differs` | the field begins with `SCE_` and the value's name is another |
| `constant-number-differs` | the numbers differ and the value has no `note` |

And held to the store, as an error code's name is:

| code | when |
|---|---|
| `constant-not-in-image` | the file has no such field of that type, or it has another number or type |
| `constant-error-code` | the constant is an error code of that firmware's table |
| `constant-other-platform` | the source's platform is not the names file's |
| `constant-other-firmware` | the source's firmware is none that the names file is measured at |
| `constant-name-not-verified` | pending: no store is read, or it holds no such file of that firmware |

An edit that names a `model` is held to the store at once, and is refused where none is read.

An automatically accepted `argument-flow` source also carries optional `flow` provenance:
`{"callees": ["calleeName"], "named": "names"}`. The producer records each hop's
callee and the attribution (`names`, `FreeBSD page`, or `FreeBSD syscall table`) beside
`chain`. Header reads these structured fields; an older source with only prose makes no
structured claim about its callees or attribution.

## A model's reading (atl-107.1)

The owner allowed hosted models on 2026-12-02. A model's choice uses `model-reading`,
kept apart from a person's `reading`, with four required, nonempty string fields:

| key | meaning |
|---|---|
| `model` | the model identifier supplied by its provider |
| `image` | the image the model read |
| `at` | an address, `0x` followed by hexadecimal digits, as for `reading` |
| `insn` | the instruction at that address as the model read it: mnemonic and operands |

```yaml
{"for": ["returns"], "kind": "model-reading", "model": "example/model", "image": "synthetic.sprx", "at": "0x10", "insn": "mov eax, 1"}
```

It backs the same parts as `reading`, including prose, chosen arity and an error name where
Sony's table has no code. Missing or empty fields and malformed addresses are `bad-source`.
The instruction is preserved verbatim; atl-107.7 holds it to the listing. This kind names no
caller `corpus`. The typed form is `model-reading <model> <image> <at> <insn>`; the last field
keeps the rest of the line. The reader and writer keep every field through saving and copying.
Evidence identifies the model and instruction, and review lists them with the choice's source.
A merged batch is accepted; a model never sets `ready`.

## A model's choice by a console's run (atl-107.94)

A value that a console's run returned, and that was known without its dump, can show where a field
begins and how wide it may be ([hardware-schema.md](hardware-schema.md#known-values)). The owner
allowed models to cite such a run on 2026-12-30. The kind is `model-run`, with three required
fields: `model`, as in `model-reading`; `run`, the run's id; and `tag`, the observation of that
run.

```yaml
{"for": ["type"], "kind": "model-run", "model": "example/model", "run": "synthetic-run", "tag": "call1"}
```

It backs the `type` of a field of names/, or the number of a constant
([below](#the-number-of-a-constant-by-a-run-atl-107119)), and nothing else (a structure of
annotations/ has no run laid over it that could show the field, so `bad-source` there): a name and a
`doc` are the model's words, and cite a reading as before. The offset is the field's own, so it is
not repeated. `check` and the edit gate hold the source to the run (`run-shows-no-field`): a value
of that observation is known at the field's offset and is not 0, the values known there prove that a
field begins, and one of the type's width reads as each of them. Where several widths fit, the
choice among them is the model's, and the header says that the width is not measured.

Why the model's name is in it: a value shows a field and never its signedness or its meaning, so
the type is still somebody's choice, and a review lists it as the model's. A person's `console-run`
is unchanged. The size of a structure has no source of this kind: it is the measured
extent, which `check` holds the fields to, or a length the library hands on
([above](#where-a-field-begins-and-what-the-code-was-read-doing-atl-10787)). A take to the other platform leaves the source behind, as it does one
of an image, and a `console-run` too: a run is of the platform it was made on. `check`, the edit gate
and the review refuse a source of either kind that cites a run of the other platform
(`run-of-another-platform`, atl-107.120).

### The number of a constant by a run (atl-107.119)

A value of a set may cite a run for its number, with `for: ["value"]` alone. `run` and `tag` name an
observation that holds a number beside what a person at the console did or saw
([hardware-schema.md](hardware-schema.md#numbers-beside-what-a-person-did-or-saw)):

```yaml
- {"value": 1, "name": "SCE_SYNTH_LAMP_RED", "sources": [{"for": ["value"], "kind": "model-run", "model": "example/model", "run": "synthetic-run", "tag": "red"}]}
```

`check` and the edit gate compare the number with the observation (`run-shows-no-number`). They refuse
a number that the observation does not show, a run that is none of this library at the file's platform
and firmware, a tag that the run does not have, an observation without a number or with one that goes
with something else too, and an observation of a place that is no field with this set as its type. The
number is compared at the width of the field, which is the set's `base` or the type of the field that
the set is bound to, with a sign or without. An observation that is narrower than the field is refused.
One that is wider is accepted only where its number fits in the field, so that the bytes beyond it are
0: a program that sets 4 bytes of which the library reads 1 still shows that byte's number. Where the
width of the field is not known, the source is refused.

What the number means is the person's at the console. The header, the manual, the evidence and the
review say so, and merging accepts it. The run gives no name and does not show that the set is the
field's type.

Where a run's record leaves an observation of the same field out, the evidence and the review say which
one, its number and why, and `check` and the answer to a submission (`notes` of a dry run, `message` of
an applied one) give a line for it. A line of the log that has the field's word and that the record does
not read for the field is told in the same places, with its number and the reason; at a single source,
such lines with other numbers are counted together. The header and the manual say it only at the value
with the same number, and give the observation's tag or how many lines there are, because no words of a
log are published: `the run also gave 0x10 for right-gui, which its record does not count`. They say too
where a line names the field and its number cannot be read. It is no fault: who accepts the number
decides what it weighs.

## Reading addresses held to the image (atl-107.7)

The edit gate and `check` use the same verifier for a person's `reading` and a
`model-reading`. A reading about a function (including arity, returns, params,
and behaviour) must start an instruction in atlas-decomp's listing of the image.
An instruction interior, a data address, or an address outside the mapped image
is refused.

A reading about data (a global, a structure or any of its fields, a scalar or
object, or a constant's value) may cite either an instruction accessing it or
the data's own bytes. An address in an executable segment must start an
instruction; an address in a mapped non-executable segment reads data bytes and
passes. For a constant's value in a model's submission the gate asks more
([mcp.md](mcp.md)): the submitted function or a direct callee refers to the data, and `insn`
quotes it. An address outside all mapped segments is refused. The attached subject
and the address select the rule; no provenance field is added (owner, 2026-12-04).

For a model reading at an instruction, `insn` must equal the listing's mnemonic
and operands exactly, without changing case or whitespace, but for a symbol that had no name yet when
it was quoted ([architecture.md](architecture.md)). Where the source has
a described function, the instruction must belong to it or one of its direct
callees, including tail calls. Transitive callees do not qualify. A source at
data bytes still requires the model source's nonempty fields; it has no
instruction to compare against the listing.

A reading is of the entry's own image. For two kinds of function a source of the
signature may name another one as its `image`, a caller's on the same platform and
firmware, because the function's own code shows nothing of the choice:

- a function that is one indirect `jmp` (ATL-107.47): its `returns`, its `arity` and the
  `name` and `type` of its parameters, at an instruction of a function that calls it in
  a measured image;
- a function that passes the parameter on unchanged to a system call on every way
  through it (atl-107.92): the `name` and the `type` of that parameter, at a call of the
  function in any system library.

The entry has no key for either: the gate and `check` read both in the images each time.
Any other source of another image is refused as `reading-image-mismatch`, with the reason
where the parameter, the call or the image's name is the reason. A name that is none of the
firmware's system libraries in the store is refused too. Without a store nothing says whether a
caller may be cited, so each signature source of another image, of any function, is not
verified (`reading-not-verified`).

What the function passes on is read, and not how many arguments the system call takes. A
register that the function never touches is passed on too, so an arity that is too high lets
a parameter that is none cite a call. The arity has its own source, which has to show it.

## Persistent structure identity (ATL-107.15)

Every `structures` entry must carry `id: "str_<digest>"`, after `structure`.
`<digest>` is exactly 64 lowercase hexadecimal SHA-256 digits. The ID is opaque
and names one **logical structure in one names file**, rather than one array entry.
Its default, firmware and SDK variants all carry the same ID. A version copy and a
repeated take keep the source's ID; a rename or layout change retains it. The shared ID
is the assertion of identity; no shared spelling or layout binding is required.
Two entries with one ID and the same or overlapping explicit applicability
are refused. The unscoped default is the fallback outside its explicit variants, so
it may share their ID. Renaming and relayouting a variant preserve that identity.
New structures receive one in the ordinary editor, used by people and models alike.
It is metadata: it carries no source and changes no generated header, manual or site.
C spellings and constant bindings still use the chosen name. Renaming resolves references
in the pre-edit document and rewrites identifier tokens, including function pointers,
arrays and whitespace-separated qualifiers. An unscoped names choice follows the default;
a scoped choice follows the declaration selected under its firmware and SDK applicability.
References to another variant or another structure stay with that declaration. When a
version is resolved, unscoped type references and field bindings project from the logical
default to the selected variant's spelling without changing their persisted defaults. Annotation
references resolve against the complete, unprojected catalog of all firmwares and images,
through their exact document file key, with an image-local type taking precedence over
a public spelling. Names and annotations change in the same ordinary edit transaction.
A rename is refused atomically if a single annotation spelling spans incompatible SDK
declarations and therefore cannot express the result. Owner function arms are split at
every structure-variant boundary before resolving references.
Review ownership and captured references use the logical ID. Comparison and submission
differences distinguish the variants by ID and applicability. Existing structures must
already carry IDs before editing; migrate older files explicitly.

When a take replaces an already owned copy with a different source ID, the editor
records the copy's prior ID in `previous_ids: ["str_<digest>", ...]` on the replacement.
`structure_id::record_transition` records this association before
replacing the payload, retaining earlier associations once in sorted order. Equal-ID
retakes keep it unchanged. Retained firmware and SDK variants receive the same new ID
and their own predecessor association, with their choices and applicability preserved.
The optional list contains distinct valid IDs, excluding the
current ID, and requires `id`; malformed lists fail `bad-structure-id-transition`.
Overlapping entries claiming the same current or prior ID fail `duplicate-structure-id`.
Allocation reserves current and prior IDs, so creating a new type cannot reuse an old identity.
The shared association reader uses these records for comparison, submission, settlement
and review. Every former owner follows the new key; corrections advance all their heads
and preserve returned comments in history. Copies across platforms, firmware and SDK
variants retain this metadata. It has no evidence or generated output. Migration inserts only the ID line.

An ID is required on every structure entry, including every firmware and SDK variant.
A missing ID fails `missing-structure-id`, naming the entry and directing the owner to
`atlas-cli migrate-structure-ids <file>`. Full checks, partial/save checks and ordinary
readers all require it. `check` also refuses a malformed ID (`bad-structure-id`) or two entries with the same ID and the same or
overlapping explicit applicability (`duplicate-structure-id`).
The owner can run `atlas-cli migrate-structure-ids <file>...` on explicit names and
annotations files. Allocation is deterministic, uses the entry and a collision counter
once, and keeps every existing ID. Legacy variants adopt the same logical ID, including
an ID already present on another variant. The command inserts only ID text, preserving
comments, whitespace, line endings and all other bytes; a second run writes nothing.
Migration does not resolve any store or reference clone and must be run only after
reconciling the owner's pending data edits. Legacy inline annotation globals must
be resaved separately before this strictly ID-only migration can process their types.
