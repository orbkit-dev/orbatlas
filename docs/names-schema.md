# names/ — what orbatlas adds to the schema

`names/<library>.yaml` is specified by ps4-abi's `docs/names-schema.md` at f6c51e4, which
orbatlas carries (`atlas-choices`, `names::read`, `names::write`, `names::check_all`). This page
holds only what orbatlas has added since. Every addition is additive: a file without it reads,
checks and writes back as it did, and a reader that does not know it keeps it untouched.

## Objects (ATL-16)

A person's name for a **data object** an image exports, or imports from another library, keyed by
its NID. The decompiler's C shows the object by this name (a person's name wins over ps4libdoc's,
which wins over the bare NID), and says where the name came from. Objects reach no header.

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

## No restrict

C99's `restrict` qualifies a pointer, not what it points at, so the argument is passed the same
with it or without it; it is no C++ keyword, and the headers are included from C++ too. names/
never spells it. A parameter taken from a FreeBSD page that spells it (FreeBSD 11's stat(2),
`struct stat * restrict sb`) is written without it (`struct stat *`), its note says so, and a take
leaves out the `restrict` of a type it keeps. A type spelled with it by hand is `unknown-type`,
the message saying how to spell it. A take whose type the check cannot size at all is refused,
with why, rather than leave the argument with no place in the list.

## A chosen arity's parameter list (ATL-54, decision-15)

ps4-abi decision-39 lets a function entry carry `arity: {value: N, sources: [...]}`, the integer
arity a person chose within the measured bounds. With it, the entry's `params` settle the float and
the stack ceilings as well, each 0, where every one of the N parameters has a `type` a source backs
and of the integer class: a pointer, or a scalar of the sizes table that is not a float (`int`,
`size_t`, `uint32_t`, ...). The float ceiling is settled so; the stack ceiling only for N ≤ 6, which
all fit in registers. A `float`, a `double`, a `long double`, a structure or array passed by value,
a type the tool cannot size, a type no source backs, or an empty list settles neither. Nothing is
added to the file: the bounds follow the list, and the header's note and the evidence say they are
the chosen list's, not a measurement's.

A measured float floor or stack floor above 0 still contradicts such a list:
`fewer-floats-than-the-floor` or `fewer-stack-than-the-floor`, as before.

## Ready on an unspecified declaration (ATL-54)

`ready: true` says the entry says what it can. Where the header declares the function with
unspecified arguments (`f()` in C, `f(...)` in C++: no `params`, nothing measured, or a list that
waits for exact arity), the mark is a fault. The generator's own verdict decides it. The other
elements a ready entry still misses (`ready-but-missing`) are listed and do not fail.

| code | when |
|---|---|
| `ready-but-unspecified` | an entry marked ready that the header declares with unspecified arguments |
