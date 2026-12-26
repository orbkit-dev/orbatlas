# Globals

A global in the C (`xRam…`, `iRam…`, or an object the image exports or imports by its NID) is
named with **Name…** (F2) from its token menu, or with **Name the global…** in the palette. Its panel
opens in the floating window over the columns, the C usable beside it, titled *Name the global at* its address (*Name
the object at* for one the image exports or imports), with where a name goes: *for reading only*, or
*goes to the header* for an object named by its NID. The lines of the C that print it are marked
green as what Apply would change. **Cancel** or **Esc** closes it.

![Name… on sceTinyDeviceSize's global: device_size proposed, and what the datum is](img/name-it.png)

## An address printed as a number

decomp prints the address of a datum it has no name for as a number: `pthread_once((int4
*)0x10070,fn_ba0)`. Where the instructions of that line take that very address (a `lea` relative
to `rip`, or a call given it by one in an argument register) and it lies in the image's writable data
or bss, the number is that global: its menu offers **Name…** and the names proposed, as any
global's. A function's address printed as a number is that function, passed by its address: Follow
it, Name…. A number the line's instructions do not take, or one outside the image's data, stays a
number. Once named, decomp is told the symbol and prints `&fn_ba0_once`.

## Names proposed from the code

Under the question are the names proposed from what the code does with the global, the first on
green with the fact it rests on. For example, `sceTinyDeviceSize returns it: its read at 0xcc7
reaches its return at 0xccf unchanged` proposes `device_size`. **Take device_size** names it in one
edit and closes the panel. The token menu offers the same as its first item, **Accept
device_size**, *proposed · Enter*. A global whose code proposes nothing gets no proposal.

A global whose accesses fit a structure this image's annotations already have is proposed as **an
instance of**
it: every access begins at a field of the structure, stays inside that field, and has the offset and
the width an access to an instance already laid has, from the same function. For example, `an
instance of SysctlMibCache? accessed at +0x0 8 B, +0x8 4 B, +0xc address by fn_16ff0, as
trcmem_total is by the same`. Where the ranges right after it fit too, it is proposed as an array of
them. Take places it under a name made of the structure's and the address, which you can change.

A global whose address is given to a call is proposed from what the call takes it as. Given to
`pthread_once` as its once control, it is proposed `<the function run once>_once`
(`fn_ba0_once`, or `dmem_init_once` once that function is named `dmem_init`); given to a function
whose prototype is declared, the parameter's own name (`once_control`). Once it is named, a
parameter declared `T *` proposes its type, `T`: **Take the type pthread_once_t** gives it that type
and its size, and the C shows `pthread_once(&dmem_init_once,dmem_init)`.

## What is it?

When the instructions load a global's value and access memory through it, the panel proposes
**A pointer to a structure** and starts at **A variable of its own**. It lists every constant
offset found through that value, its width, read/write direction, instruction and function
addresses, and the load it follows. These are access spans, not established field boundaries
or a complete object size. Adjacent globals loaded and dereferenced are separate pointers;
the proposed in-place range excludes them. An address taken with `lea` and accessed in place
keeps its in-place range proposal. A structure or variable you already named is kept.

Name the variable and type a pointer to a new structure, leave its size empty, then choose
**Take pointer proposal** to create the observed fields in one edit. Undo removes both.
Overlapping spans or negative offsets keep their evidence and say why automatic creation is
unavailable; you can still type a type and name fields manually as described below.

The panel first asks what the datum is:

- **A variable of its own**: a name and a type, at its own size, written in one edit. A global
  the code loads and then reads or writes through (`mov rdi, [0x10068]`, then `[rdi+0x8]`) is a
  pointer: type it `struct TinyPair *`, a pointer to a structure of this image or to one not
  defined yet, and the C reads through it (`*(int8 *)((int8)tiny_handle + 8)`, or
  `tiny_handle->second` once the structure is laid out). Under the type, the image's structures
  are offered as pointers (`TinyPair *`), and **a new structure…** names one in place; typing
  `TinyHandleState *` for a structure the image has not opens the same box, *TinyHandleState does
  not exist yet*. **Make it and use it** names the variable, types it `struct TinyHandleState *`
  and makes the structure in one edit: a structure of this image with no instance and no field,
  its **size** given or left empty, not known until its fields say. **Apply** alone keeps the type
  a pointer to a structure not defined yet. A structure laid where a variable was stays in
  [Module state](structures.md#module-state) with one instance fewer;
- **A field of a structure**: a structure laid over the range around it, for bytes that are the
  structure itself, not a pointer to one. The range is inferred
  from the accesses around it, proposed on green; **change where the structure starts or ends**
  shows where it **starts** and its **bytes**. Name the **structure**, the **variable** (left
  empty, it is named as the structure), and **this field**, whose offset and size the panel says;
- **One of several alike**: it is one of the structures this image has for reading, picked from
  them (each with its size and how many fields it names). Its size and fields are the structure's.
  Give how many lie one after the other (**count**, an array where it is more than 1) and the
  variable's own **name**.

An object the image exports or imports is a variable named by its NID: the panel asks nothing of
what it is, and its source is required before Apply, since its name goes to the header. Under the
form, *measured* says the accesses the measurement found; **every measured access** lists them.

A variable typed as an array holds each measured read or write in one element. For example,
`uint8_t [152]` accepts byte reads anywhere inside it; `uint32_t [38]` accepts four-byte accesses
at offsets divisible by four. A narrower, wider or misaligned access is refused, naming its
offset, width and element type and asking for a structure to type such a buffer. Arrays need
known element sizes and access widths. Multidimensional arrays use their innermost elements.
An array of structures accepts an access wholly inside one element and one of its known fields;
an unknown layout or padding does not prove a fit. A scalar keeps its single-start rule: an
access beginning inside it is refused. These are the same checks used by submission and Save.

Where the image itself says how large the global is, a type of another size is refused with both
sizes: `uint8_t is 1 byte and the global at 0x10040 is at least 0x1c bytes: the code of fn_ba0 goes
over it in 4 steps of 8 bytes (instruction 0xbb5)`. The image says it in its export table, for an
object it exports, or in a loop that goes over the global to a constant end. A range proposed from
the accesses is a guess and refuses nothing.

A structure is a type: it is defined once, and any number of globals are instances of it, each with
its own name. The C shows each by its name, with the structure's fields: `trcmem_total.name` and
`trcmem_avail.name`. A field named on one instance is the structure's, so every instance has it. An
instance is held to its own measured accesses as it is placed: a structure that does not fit them is
refused ([annotations/](../annotations-schema.md)).

A structure laid at the address has **Edit the structure**, which opens
[Module state](structures.md#module-state) at it: its bytes, its fields, and its instances.

A global you named has **Take the name away**: its name and its type go in one edit, and its
bytes are unnamed again (an instance's structure stays). Undo brings it back.

![A pointer to TinyHandleState, which the image has not: the box that makes it](img/global-pointer.png)

Where the name goes depends on what the global is:

- an object the image **exports** (or imports from another library) is named for the header (in
  names/), by its NID, and the panel says `goes to the header`;
- any other datum, an address of the image's own data, is named for reading only (in annotations/,
  for this image), and the panel says `for reading only`.

**Source** is what the name rests on (by default, *you: code you read* at the address), and
**change** picks another source. **Apply** (Enter) is one edit. A name the measurement refuses is refused under the
field it is about, saying nothing changed, and the panel stays open.

## A type the decompiler is not told

A variable keeps the type you give it, and its name always reaches the C. A type the decompiler is
told nothing of (no structure of this image, no header, no set lays it out: a structure removed, a
name typed with no definition) is said under the type before Apply, in amber: *The decompiler knows
no type TinyHandle*, with what it can be instead: a pointer to a structure not defined yet (`struct
TinyHandle *`, one click away where the variable is a pointer's 8 bytes), or the structure defined
in Module state. Applied anyway, decomp is told the variable as a word of its size (`xunknown8`),
so the C reads `g_ime_dialog_context`, never `iRam000000000000c070`; Name… opened on it says the
same again under its type.

![TinyHandle, a type nothing lays out, said under the type field](img/global-unknown-type.png)

## A field read through a pointer

A variable typed a pointer to a structure of this image (made with it, or one laid out) names that
structure's fields where the code reads or writes through it. On a line such as `if (7 <
*(uint8 *)((int8)g_ime_dialog_context + 0xd8))`, the variable's menu offers **Name this field of
SceImeDialogContext…**, *+0xd8, 8 bytes, as the code reads it*: the offset and the width are the
code's, its source the instruction; give the field its **name** and, if you know it, its
**type**. **Apply** is one edit. decomp is then told the structure with its fields and the
variable as a pointer to it, and the C reads `g_ime_dialog_context->text_capacity`. A local decomp
declares a pointer to it (a copy of the variable) offers the same. A field already named there is
listed with why it is not offered.

![Name this field of TinyHandleState, at +0x8, 8 bytes](img/global-field-of.png)

## Every access through a global pointer

Right click a dereference at a constant offset, or its named field, and choose **Every access
through g_context +0x18** (the action names the originating global and offset). If several
globals can originate that field's access, the menu lists each one: choose the global whose
loads you want to follow. With none, it says why no originating global can be identified.

The list shows every instruction found at that offset through that global's loads, across the
library: function, instruction address, read/write direction and width in bytes. Click a row
to read its code there, or **Open in floating window** to keep several occurrences side by side.
It reads instructions and the measured global cross-references, never decompiled text, and
writes no new measurement. Reading a global object in place does not count as a pointer access.

The walk follows register copies and direct branches within each function. A register overwritten
loses its pointer, and a call loses volatile registers. Indexed/computed addresses, pointers
spilled to the stack and indirect jumps are not followed; these limits are also said in the list.
The result describes instruction sites, not which paths execute at runtime.

For a loaded pointer, name the variable and type a pointer to a new structure (for example,
`struct Context *`). Leave the structure's size empty and choose **Take pointer proposal**.
This makes the variable and the structure's first fields in one edit; Undo removes both.
Each nonnegative offset becomes `field_0x…`, as wide as the widest observed access there.
The object's full size stays unknown. If these spans overlap or any offset is negative, the
panel keeps every evidence site and says why automatic creation is unavailable. You can still
type a type manually; unions and interior pointers are separate work (ATL-46).
