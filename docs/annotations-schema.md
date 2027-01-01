# annotations/ — what orbatlas adds to the schema

`annotations/<platform>/<firmware>/<library>.yaml` is specified by ps4-abi's
`docs/annotations-schema.md` at 8247a32, which orbatlas carries (`atlas-choices`,
`annotations::read`, `annotations::write`, `annotations::check`). This page holds only what orbatlas
has changed since.

## Alternate images (ATL-107.14)

The legacy path remains the base image's file. New alternate-image annotations live at
`annotations/<platform>/<firmware>/<image file name>.yaml`, including its extension
(e.g. `libkernel_sys.sprx.yaml`). Their schema and `library` are unchanged; the header's exact
image path and SHA-256 determine which image's addresses, globals and sources apply.
Identical bytes in the base and an alternate keep separate files in either edit order. Read, edit, save, check and review use that same image;
a base image's annotations never supply an alternate's choices.

## An internal function's description (ATL-81)

A `functions` entry may carry `doc`, a person's description of what the function does,
beside its `address`, `name` and optional prototype. It is a nonempty line of text, checked
as names/'s `doc` is. Its `sources` must back `doc` explicitly (`"for": ["doc"]`), with
one of `reading`, `model-reading`, `console-run`, `freebsd` or `sony-string` (`DOC_KINDS`). A source backing
only the name does not back the description. A measurement, call site or argument flow
cannot back it. The reader and writer preserve the description and its sources.

A description needs no chosen name: `name` may be absent when `doc` is present, and the
function is still shown as `fn_<address>`. Removing its name keeps the description; removing
the last description from an unnamed entry removes that entry. A prototype still rides on
a chosen name.

A prototype's `returns` and each parameter's `type` may be a function pointer with its signature,
`void *(*)(void *)`, by the rules of [names-schema.md](names-schema.md); a malformed one is `bad-type`. A local's
and a global's type may not.
No type holds a tab, a line break or another control character (`bad-type`, by the same document).

Like the rest of annotations/, this is for reading the image only; it belongs to no header,
manual page or site.

## Structures are types; globals are instances (ATL-40)

A structure of the image is defined once, under `structures` (ps4-abi ABI-166's form, unchanged): its
name, its size and its fields. It is a type, at no address. A global names a variable at an address
of the image's data, and is one of:

- an **instance** of a structure: its own name, the structure as its `type`, and its address. Its
  size and its fields are the structure's. With `count`, it is an array of that many structures one
  after the other;
- a **scalar**: one value, its own `size`, and a `type` where a person gave one (ABI-136.9,
  unchanged). The same entry shape can hold a typed array: its `size` includes every element.

```yaml
structures:
- {"id":"str_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","fields":[{"name":"name","offset":0,"size":8,"sources":[…]},{"name":"count","offset":8,"size":4,"sources":[…]},{"name":"mib","offset":12,"size":44,"sources":[…]}],"name":"SysctlMibCache","size":56,"sources":[…]}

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
`structures` with a newly allocated ID, the fields, the size and the sources, and the global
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
| `bad-size` | a scalar's `size`, or an instance's `count`, not above 0; a structure's `size` given and not above 0; an instance of a structure with no `size` |
| `overlap` | two globals' ranges overlap (an instance's range is its structure's size times its count) |
| `field-not-at-an-access-start` | a structure's field where no measured access to any instance of it began, a clear being none (decision-21; [below](#a-clear)); said at `structures[i].fields[j]`. Filler, a field typed `uint8_t [N]`, may begin anywhere, as in names/ (ATL-59.21) |
| `access-across-fields` | a measured access to an instance, no clear, crosses a boundary of its structure's field |
| `access-across-the-range` | a measured access runs across an edge of an instance (of an element of an array) |
| `access-inside-a-scalar` | an access starts inside a scalar; for a typed array, an access does not fit its element type (the message names its offset and width and recommends a structure) |
| `no-access-in-range` | no measured access touches an instance's range |
| `step-not-the-element-size` | no access goes over an array by its element's size, or by several of them in an unrolled loop, and one goes by another step (the message says the step and the instruction) |

An array's elements are held to its indexed accesses too, those at `base + index * step`, where the
step is the element's size, or several elements in an unrolled loop: every access of every function
that goes by the step is made again one element further, and in more than one place an element where
the step is only two (`atlas_choices::stepped`). measured/ does not list them, so they are read from
the image in the store, of each function measured/ lists as taking an address in the array. Without
the image, a field of an array where measured/ has no access begin is `pending` and refuses nothing.

An element's address that a function computes and hands to another function of the image, in a
parameter register of a call by its address, is followed into it (atl-107.84): what that function
and those it calls reach through the parameter is held as an access to the element, read as
`reach.json` is ([measure.md](measure.md#what-the-code-reaches-through-each-argument)). It comes
through a call, and that is said: with what the array's count rests on, and in a refusal, which
names the function and each call. A parameter changed before the access, an address of another
object, an import and a call through a register or memory give nothing. An address kept in memory
is not followed, and neither is a function with a switch or one that takes too long to read. A piece
of a copy that function makes of the element begins no field, but for the one the copy starts with
([names-schema.md](names-schema.md#where-a-field-begins-and-what-the-code-was-read-doing-atl-10787)).
So does a piece of a copy the first function makes itself, at `base + index * step` with one index
for all its pieces (atl-107.100). Of the accesses measured/ lists, those at an exact address, no
piece of a copy is known: a field may begin at each.

A structure no global is an instance of (a local's type) is held to no access.

### A clear

One rule says what is a clear, for names/ and annotations/ alike (`atlas_choices::names::is_clear`,
[names-schema.md](names-schema.md#a-clear)): a store of zero wider than 8 bytes, or a store of one
repeated byte wider than **each** field it overlaps (owner, 2026-12-29) that covers each of them
whole. It begins no field and crosses none. measured/ records no value a store to a global writes,
so there it is known only of the accesses read from the image: an array's indexed ones, and those
through an element's address handed to a function. Every other access that crosses a field's
boundary is refused, a copy of the whole structure among them, whatever narrower accesses prove of
the fields inside.

A typed array global accepts full-width accesses aligned to its scalar element size. Nested
arrays use their innermost elements. A structure element needs an explicit size and a known
field containing the access within that element. Unknown sizes or widths, padding and accesses
crossing an element or field refuse. The editor, submission gate and persisted check share this
rule; scalars keep their single-start rule.

A structure a global points to may have no `size` yet (owner, 2026-10-16): its fields say how far it
reaches, and decomp is told it that far, rounded up to 8 bytes (with no field, nothing is told of
it). A scalar typed one pointer to it, `struct X *` or `X *`, is what reaches it: decomp is told the
scalar as a pointer to it once it is told, `void *` before.

### A global's type and the size the image gives (ATL-107.67)

A type whose size is known to differ from the size its global is known to have is refused where it
is given: by the edit in the window, by a submission and its dry run, and by a review, which says
`global-size` for a type the pull request adds. The refusal gives both sizes and where the global's
is from. Two things say a size:

- the image's export table, for an object it exports: the type is as many bytes (a structure laid
  over several objects may be more);
- a loop of a function over the global, from its first byte, by a constant step to a constant end:
  the global has at least the bytes it reaches, so a smaller type is refused and a larger one is
  not. A loop that anything else may end says nothing (a value in the data, a count its
  instructions do not give, a call's result), but for a search left at the entry the caller asks
  for; nor does an access that a turn of the loop may go round, or a function with a switch.

Nothing else is known, and nothing else refuses: a candidate range of measured/, the distance to the
next global, the widest access, and the size of an edit or of an entry with no type are proposals or
choices. No size is compared for a type of unknown size, a structure of the file whose `size` is not
given (whatever its fields reach), an imported object, or a global whose bytes the file splits
between several. An array of a structure is an instance with a `count`.

`check` and a save read no image, so a file written before this rule reads, passes and saves as it
did. Such an entry can be renamed, sourced and given a type no further from the global's size; one
further from it is refused. A review reports it where the pull request adds it or changes its size.

### A field's type fills it (ATL-42)

A field's type whose size this tool knows is as many bytes as the field: `int [11]` is 44, a
pointer 8, a structure of the file its size. Otherwise `check` refuses it as `bad-size`, at
`structures[i].fields[j].type`. Decomp is told the bytes no field names as `field_0x<offset>`.

### A scalar's type from a header (ATL-48)

A scalar's `type` may be a type a header tells decomp (`pthread_once_t`, which a prototype's
parameter names), at that type's size: decomp is told the type before the scalar. A scalar of
another size, or of a type decomp is told nothing of, is told as a word of its own size
(`xunknown8`), so the C names it all the same, and the C's notes say which type was not applied
and why.

## A local split (ATL-45)

A person splits a local decomp merged with the same `locals` entries, two additions:

- **Definitions share a name.** Several register entries of one function (`register` and `at`,
  each a definition's first-use address) may carry one `name`: they are one variable. They name
  one `type`, or none. decomp is told one symbol per definition, limited by its first-use address
  (`type varnode`); it declares a name once per symbol, so the second and later are told as
  `<name>__2`, `<name>__3` and shown as the name, declared once. A definition decomp keeps in no
  register (a global's value it copied) takes no symbol: the C shows the name on the tokens that
  print it, display only.
- **A stack slot's ranges.** A stack entry with `from` and `to` (the first and the last
  instruction of the range, inclusive) names the slot between them only:

```yaml
locals:
- {"function":"0x16ff0","stack":"-0x48","from":"0x17010","to":"0x17109","name":"mib_len","type":"size_t","sources":[…]}
- {"function":"0x16ff0","stack":"-0x48","from":"0x1712b","to":"0x171e9","name":"dmem_path","type":"char [32]","sources":[…]}
```

A range is never told to decomp: a slot whose address is taken stays one variable there. The C
shows each range's name on the slot's tokens of its instructions (and on those after it until the
next range begins) and declares its variable under the slot's, display only. An entry of the
whole slot (no `from`) is told to decomp as before, and may stand beside its ranges.

| code | what |
|---|---|
| `duplicate` | one name on two locals of a function that are not definitions of one variable (register values, or ranges of one slot), or on such definitions with two types |
| `bad-range` | `from` and `to` on a register's entry; one of them alone, or not an address; `from` after `to` |
| `overlap` | two ranges of one slot share an instruction |

### Unions of an image (ATL-46)

A `structures` entry may add `kind: union`; leaving `kind` out keeps the existing structure
layout (`kind: structure` is also accepted). The schema stays `orbatlas-annotations/1`.
Every union member has `offset: 0`, a unique name, its own type, size and sources, with the same
source rules as a structure field. The union's size is the largest member's size. `size` may be
omitted; if supplied it must equal that maximum. Members overlap intentionally. A member's
known type still fills its declared size, including an array's count.

```yaml
structures:
- name: Scratch
  id: str_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
  kind: union
  fields:
  - {offset: 0, size: 8, name: count, type: size_t, sources: [{for: [name, type], kind: reading, image: synthetic.sprx, at: '0x100'}]}
  - {offset: 0, size: 32, name: path, type: 'char [32]', sources: [{for: [name, type], kind: reading, image: synthetic.sprx, at: '0x100'}]}
  sources: [{for: [structure], kind: reading, image: synthetic.sprx, at: '0x100'}]
```

Decomp receives a union declaration. A local may take `union Scratch` in Customize variable;
a global may be an instance of `Scratch`, including an array of instances. These are reading aids
for this image, saved in annotations/, and generate no header.

Union member edits and removals use the member's name; a rename carries both its old and new
name. Offset-only field, split and merge commands refuse on unions. Changing a union's size
separately also refuses: adding, retyping or removing a member determines the maximum.

## A model's reading (atl-107.1)

Annotations accept the same [`model-reading` source](names-schema.md#a-models-reading-atl-1071)
as names/: `model`, `image`, `at` and `insn` are required nonempty strings, and `at` is a
hexadecimal address. Internal functions, locals, globals and structures keep that source when
read and written. Missing address or instruction is `bad-source`, as for names/. These remain
GUI-only reading aids. The app's source gate checks the same fields before an edit is applied.

## Explicitly open reading items (ATL-107.2)

The additive `reading_open` section of `orbatlas-annotations/1` keeps reasons beside the
function's annotations, including exported functions (which cannot be named under `functions`).
Each entry follows [the schema](../schemas/reading-open.schema.json):

```yaml
reading_open:
- {"function":"0x100","item":"local:stack:-0x28","reason":"Needs a caller that shows the meaning","sources":[{"for":["reason"],"kind":"reading","image":"synthetic.sprx","at":"0x100"}]}
```

`function` is the function's entry address in this exact image. `item` is the key returned by
`Atlas::reading`: `local:stack:<offset>`, `local:register:<register>:<definition address>`,
`variable:<decompiler spelling>` for a variable without storage, `function:<address>` for an
internal function, or `global:<address>`. Repeated uses are one item. Reasons must be nonempty
single lines, sourced through the usual source gate; a model retains its model-reading source.
There is at most one reason per (function, item). `ReadingOpen` with no reason removes it. Variable
keys also save an optional `fingerprint` with `type` (the displayed C type, whitespace normalized)
and `first_use` (a hexadecimal instruction address). The reason is of the variable its fingerprint
leads to, not of the one that has its name now: the reasons and the open variables of one
fingerprint are paired in the order of their numbers where they are equally many. Where they are
not, all of them are stale: moved, or orphan where the C has no variable of that name. A missing
fingerprint is followed nowhere and is unverified; an empty one is of the variable of its own name
or stale. The key in the file is therefore the name at the last edit of that function, which writes
the followed reasons under their names of now. `check` reads no C, so it holds the form of a key
and a fingerprint and says nothing of what they are of. These stale reasons remain visible in
reading and review but never apply, and their functions return to the queue. Re-saving an
unverified reason adds its fingerprint, and `atlas-cli fill-reading-fingerprints` does it for every
reason saved before there were any; replacing a moved or orphan reason first requires removing it.
A part the C does not give (an undeclared stack area has no type) is absent, and absence is
compared like any other answer. A `local:` key is its storage and needs no fingerprint: its reason
is an orphan once the C has no local there, and otherwise applies. So is a `global:` or `function:`
reason once the function's C no longer refers to that global or function, and a `step:` reason once
its form has no such step. An item that is only settled, or a step that is done, keeps its reason.
See [MCP's variable reason rules](mcp.md#variable-reasons-and-changed-c).

The reader, writer and checker in atlas-choices preserve and validate the section. The session
saves, undoes and reviews it like every annotation. Review shows the reason as an open reading
item. Nothing here changes export progress, ready, or generated headers and manuals.

A named stack range appends `:from:<address>:to:<address>` to its storage key. A register
value named by the display alone still uses the annotation's register and definition address,
so a decompiler temporary is settled when the chosen name is applied to its C tokens.

The same [image address rules](names-schema.md#reading-addresses-held-to-the-image-atl-1077)
apply here: internal functions and locals require instruction starts. Globals,
structures and their fields may cite instruction starts or mapped non-executable
data bytes. Model instruction citations retain their exact quotation and scope
checks. The source schema is unchanged.

## Persistent structure identity (ATL-107.15)

Every explicit `structures` JSON object must carry `"id":"str_<digest>"`.
`<digest>` is exactly 64 lowercase hexadecimal SHA-256 digits. The opaque ID is
unique among structures in **one annotations file**, independent of the name,
layout, instances and library readers of that shared image file. It is not a
console identifier. New editor-created structures receive it once; renames and
field or size changes preserve it and rewrite C type references. Ownership,
review history, return comments and captured references follow that ID through
the ordinary submission, commit and review path. Fields remain in the same entry.

The ID is required. Full and partial/save checks and ordinary readers refuse a missing
ID (`missing-structure-id`), naming the entry and saying to run
`atlas-cli migrate-structure-ids <file>`. `check` also refuses `bad-structure-id` and
`duplicate-structure-id`. Migrate older files explicitly before editing them.
If an ID is replaced, optional `"previous_ids":["str_<digest>", ...]` retains
its prior identities through the same `structure_id::record_transition` path as names.
The list is distinct and sorted, excludes the current ID, and requires `id`; malformed
lists fail `bad-structure-id-transition`. Overlapping entries claiming the same current
or prior ID fail `duplicate-structure-id`. Allocation reserves prior IDs too, preventing
identity reuse by a newly created type. Comparison and review consume that recorded
association, moving every owner's review head and returned history to the replacement.
Equal-ID copies retain it unchanged; ordinary migration still inserts only the ID.
C type references use the shared identifier-token rewrite, including nested
function pointers, arrays and qualifiers separated by tabs. A public rename also
updates references in this file in the same ordinary edit transaction, resolved at
this exact firmware and image using the complete, unprojected measurement catalog and
the document file key; a same-spelled image structure retains its own references. Owner
SDK arms are split at every structure-variant boundary. A rename needing different
spellings across those intersections is refused atomically.
IDs carry no evidence and reach no
generated output. The names schema's migration section specifies
`atlas-cli migrate-structure-ids <file>...`; for this one-JSON-object-per-line
format the migration inserts the ID member on the existing structure line,
retaining every existing byte around it. It does not reserialize the object.
