# annotations/ — what orbatlas adds to the schema

`annotations/<platform>/<firmware>/<library>.yaml` is specified by ps4-abi's
`docs/annotations-schema.md` at 8247a32, which orbatlas carries (`atlas-choices`,
`annotations::read`, `annotations::write`, `annotations::check`). This page holds only what orbatlas
has changed since.

## Structures are types; globals are instances (ATL-40)

A structure of the image is defined once, under `structures` (ps4-abi ABI-166's form, unchanged): its
name, its size and its fields. It is a type, at no address. A global names a variable at an address
of the image's data, and is one of:

- an **instance** of a structure: its own name, the structure as its `type`, and its address. Its
  size and its fields are the structure's. With `count`, it is an array of that many structures one
  after the other;
- a **scalar**: one value, its own `size`, and a `type` where a person gave one (ABI-136.9,
  unchanged).

```yaml
structures:
- {"fields":[{"name":"name","offset":0,"size":8,"sources":[…]},{"name":"count","offset":8,"size":4,"sources":[…]},{"name":"mib","offset":12,"size":44,"sources":[…]}],"name":"SysctlMibCache","size":56,"sources":[…]}

globals:
- {"at":"0x58040","name":"trcmem_total","sources":[…],"type":"SysctlMibCache"}
- {"at":"0x58078","name":"trcmem_avail","sources":[…],"type":"SysctlMibCache"}
- {"at":"0x61578","name":"direct_memory_size","size":8,"sources":[…]}
```

| key | | |
|---|---|---|
| `name` | required | a C identifier: the variable's name, which the C shows (`trcmem_avail.name`) |
| `type` | an instance: required; a scalar: optional | an instance's structure, `SysctlMibCache` or `struct SysctlMibCache`; a scalar's type, as names/ spells one |
| `at` | required | `"0x…"`, its first byte |
| `size` | a scalar only | a scalar's size in bytes, above 0. A global with no `size` is an instance |
| `count` | an instance only, optional | how many structures lie one after the other from `at`, above 0; 1 when left out |
| `sources` | required | what backs the name, and the type where there is one |
| `note` | optional | |

A field belongs to the structure, so every instance has it. Decomp is told each structure once, and
each instance as a symbol of that structure at its address. Decomp keeps types and symbols in one
namespace: a structure that a global is named as too is told to decomp as `<name>_t`.

### Today's inline form

Before ATL-40, a global structure was laid inline at its address, its name doubling as the
variable's:

```yaml
globals:
- {"at":"0x58040","fields":[…],"size":56,"sources":[{"for":["structure"],…}],"structure":"SysctlMibCache"}
```

`annotations::read` reads it as a structure and an instance with the same name: the structure under
`structures` with the fields, the size and the sources, and the global
`{"name": "SysctlMibCache", "type": "SysctlMibCache", "at": "0x58040"}`, its sources backing the
name and the type. A structure of that name already in the file with the same layout is the one the
instance takes; one with another layout leaves the new structure named `<structure>_<at>`. Nothing
changes on disk until the file is next saved, which writes the new form. An inline entry that does
not name its structure, its address and its size is left as it is, and refused.

### What `check` refuses

Besides ps4-abi's codes, as they apply to the new form:

| code | what |
|---|---|
| `unknown-structure` | an instance's `type` names no structure of the file |
| `bad-entry` | a global with `fields` of its own; a scalar with a `count`; an inline entry that could not be read |
| `bad-size` | a scalar's `size`, or an instance's `count`, not above 0 |
| `overlap` | two globals' ranges overlap (an instance's range is its structure's size times its count) |
| `field-not-at-an-access-start` | a structure's field where no measured access to any instance of it began (decision-21); said at `structures[i].fields[j]` |
| `access-across-fields` | a measured access to an instance crosses a boundary of its structure's field |
| `access-across-the-range` | a measured access runs across an edge of an instance (of an element of an array) |
| `no-access-in-range` | no measured access touches an instance's range |

A structure no global is an instance of (a local's type) is held to no access.

### A field's type fills it (ATL-42)

A field's type whose size this tool knows is as many bytes as the field: `int [11]` is 44, a
pointer 8, a structure of the file its size. Otherwise `check` refuses it as `bad-size`, at
`structures[i].fields[j].type`. Decomp is told the bytes no field names as `field_0x<offset>`.

### A scalar's type from a header (ATL-48)

A scalar's `type` may be a type a header tells decomp (`pthread_once_t`, which a prototype's
parameter names), at that type's size: decomp is told the type before the scalar. A scalar of
another size is not told to decomp, and the C says why.
