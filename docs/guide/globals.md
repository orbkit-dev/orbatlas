# Globals

A global in the C (`xRam…`, `iRam…`, or an object the image exports or imports by its NID) is
named with **Name…** from its token menu, or with **Token > Name the global…**. Its panel opens in
the evidence column's place, beside the C; **Cancel**, **Esc** or its **✕** closes it.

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

At the top of the panel are the names proposed from what the code does with the global, each with
the fact it rests on and how it would be taken. For example, `sceTinyDeviceSize returns it: its read
at 0xcc7 reaches its return at 0xccf unchanged` proposes `device_size`. **Take device_size** names it
in one edit and closes the panel. The token menu offers the same Take directly. A global whose
code proposes nothing gets no proposal and no Take.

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

The panel first asks what the datum is:

- **a single variable**: a name and a type, at its own size;
- **a field of a structure**: a structure laid over the range around it. The range is inferred
  from the accesses around it (a proposal: change it as you read it), **range from** and
  **bytes**. Name the **structure**, the **variable** (left empty, it is named as the structure),
  and the field, given as its offset in the structure and its address;
- **an instance of an existing structure**: pick one of the structures this image has for reading
  (each with
  its size and how many fields it names). Its size and fields are the structure's. Give where it
  begins (**at**), how many lie one after the other (**count**, an array where it is more than 1),
  and the variable's own **name**.

A structure is a type: it is defined once, and any number of globals are instances of it, each with
its own name. The C shows each by its name, with the structure's fields: `trcmem_total.name` and
`trcmem_avail.name`. A field named on one instance is the structure's, so every instance has it. An
instance is held to its own measured accesses as it is placed: a structure that does not fit them is
refused ([annotations/](../annotations-schema.md)).

A structure laid at the address has **Edit the structure**, which opens the
[Structures](structures.md) workspace at it: every field and gap of it, what the gaps' accesses propose,
and its instances.

The measured accesses are folded under their count. Click the count to list them.

Where the name goes depends on what the global is:

- an object the image **exports** (or imports from another library) is named for the header (in
  names/), by its NID, and the panel says `goes to the header, by its NID`;
- any other datum, an address of the image's own data, is named for reading only (in annotations/,
  for this image), and the panel says `for reading only`.

**source** is what the name rests on (by default, the code you read at the address), and **change**
picks another source. **Apply** is one edit. A name the measurement refuses is refused under the
field it is about, saying nothing changed, and the panel stays open.
