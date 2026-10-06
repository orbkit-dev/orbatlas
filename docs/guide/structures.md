# Structures and module state

## Structures

The Structures tab, behind the C, holds every structure, in two sections that are never one:

- **API structures — in the headers**: the structures functions take or return through their
  arguments, named in names/ and declared in the headers. Their offsets and sizes are a
  measurement's (◐): only names and types are typed.
- **This image's structures — reading aid only**: the structures a person lays over the image's
  own data, in annotations/, for this image only. They help read the C and never reach a header,
  so every part of them is a person's: fields added anywhere, split, merged, removed, the size.

Click a section's head to fold it. Click a structure to show it. Whichever kind it is, its field
table says so at its head, and where it is saved.

### An API structure

![TinyObject: its definition, its steps, and the Fill in of its last filler](img/structures-api.png)

- On the left, under its section, is every structure an argument or a return points at, keyed by
  its function and argument until a structure is named for it, each with its progress.
- Beside it is the structure's **definition** as the header declares it now, its
  `_Static_assert`s included, marked measured, sourced or unsourced, its **bytes**, and its field
  table: each field at its measured offset (◐), its **name** and **type** typed in place (Enter,
  or a click elsewhere, writes it with the structure's source), **Merge** with the field after
  it, **Remove**.
- Below the table is what shapes it: **Add a field**, **Mark opaque**, FreeBSD's layout, and the
  named structures it may be bound to.
- Its **steps**: the structure's name, its **size** (from a measurement: nothing typed settles
  it), each run of bytes no access reaches (a **filler**), each **field**, and **ready**. **Fill
  in** for the step shown: a filler is split where an access begins or ends (**Split at +16**),
  merged into the filler beside it (**Merge into filler**). Proposals have their own Take.
  **Evidence for it**: the findings that settle the step.

### This image's structure

![This image's TinyPair, its second field removed: the gap it leaves](img/structures-image.png)

A structure of the image is a type: any number of globals are instances of it, each with its own
name ([Globals](globals.md)). Its table holds a row for each field and for each **gap**, a run of
bytes no field names:

- a field: its offset, its size, its **name** and **type** typed in place; an array is its type
  with its count, `int [11]`. **Split** it at an offset inside it (the bytes after are a field of
  their own), **Merge** it with the field after it (one field over both, under its name),
  **Remove** it (its bytes a gap again);
- a gap: `gap +0x8, 48 bytes`, with **Make a field here**, which fills in **+ field at…** with
  the gap, and the fields the gap's accesses propose, each with **Take** and the fact it rests on:
  - each offset an access to an instance begins at: `field_0x8`, 4 bytes, from the widest access
    there (`2 4-byte read/write at +0x8 by fn_16ff0, …`);
  - an address of it that a function passes to a parameter of a known prototype: that
    parameter's type, an array of as many as the gap holds from there. The address fn_16ff0
    passes to sysctlnametomib's `int *mibp` proposes `int mib[11]` over the 44 bytes to the end.
- **+ field at** an offset, its size, name and type; **size**, the structure's.

Under each row are the measured accesses to it, through every instance. Every change is one edit
and one undo step (⌘Z), and is checked as it is made: a field across a measured access, a type
that does not fill its field (`int [11]` is 44 bytes), a name twice, a field past the size, each
is refused at its row, and nothing changes.

Under the table are the structure's **instances**. A field is the structure's, so every instance
has it, and decomp is told the structure once: one change, and the C of every instance follows.

**Edit structure** on a type's card ([The code](code.md#the-cards)), or **Edit the structure** in
Name it ([Globals](globals.md)), opens the Structures tab at the structure.

## Module state

The Module state tab, behind Functions on the left, holds the module's own data: ranges of the
image's writable memory that its functions read and write. They are named in annotations/, for
this image only, and never reach a header.

![The range 0x10024 .. 0x1002c: handed out by a function, so it is API too](img/module-state.png)

(The left column is dragged wider here. The tab is narrow in the default layout.)

- On the left is each range, with how many addresses and functions reach it, marked **API** or
  **internal**. A range that a function hands out through its arguments or its return is API too:
  its **handed out** step binds it to the names/ structure, so one piece of memory has one name.
- Next to it are the range's **accesses**, as measured from the instruction stream: each field's
  offset, size and which function reads or writes it.
- Below are the range's steps (the range, handed out, a name for the structure, each field, done)
  and the Fill in of the step shown: **Name the range**, and each field's name, each with its
  source.
