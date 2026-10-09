# Structures and module state

## Structures

The Structures workspace holds every structure. Its queue lists them (**Show the structures of**
the library), in two kinds that are never one:

- the **API structures**, in the queue's groups (Conflicts, Your move, Later, Ready): the
  structures functions take or return through their arguments, named for the header (in names/)
  and declared in the headers. Their offsets and sizes are a measurement's (◐): only names and
  types are typed. One with no name yet is tagged so.
- **This image's structures**, for reading only: the structures a person lays over the image's
  own data (in annotations/, for this image), each with its size, fields and instances. They help
  read the C and never reach a header, so every part of them is a person's: fields added
  anywhere, split, merged, removed, the size.

Click a group's head to open or fold it. Click a structure to show it. Whichever kind it is, its field
table says so at its head, and where it is saved.

### An API structure

![TinyObject: its definition, its steps, and the Fill in of its last filler](img/structures-api.png)

- In the queue, in its group, is every structure an argument or a return points at, by its
  function and argument (`pl1SObUN+Jg · argument 1`) until a structure is named for it.
- In the material column is the structure's **definition** as the header declares it now, its
  `_Static_assert`s included, marked measured, sourced or unsourced, its **bytes**, and its field
  table, the same table as an image's structure's: each field at its measured offset and size
  (◐, neither typed), its **name** and **type** typed in place (Enter, or a click elsewhere,
  writes it with the structure's source), and in its **⋯** **Merge** with the field after it and
  **Remove**. Its sources and what the check says of it are the evidence of the row selected.
- Below the table is what shapes it: **Add a field**, **Mark opaque**, FreeBSD's layout, and the
  named structures the argument may take (**Use TinyObject for this argument**).
- In the result column are its **steps**: the structure's name, its **size** (from a measurement: nothing typed settles
  it), each run of bytes no access reaches (a **filler**), each **field**, and **ready**. **Fill
  in** for the step shown: a filler is split where an access begins or ends (**Split at +16**),
  merged into the filler beside it (**Merge into filler**). Proposals have their own Take.
  **Evidence for it**: the findings that settle the step.

### This image's structure

![This image's TinyPair, its second field removed: the gap selected, a field added there typed int, 4 bytes](img/structures-image.png)

A structure of the image is a type: any number of globals are instances of it, each with its own
name ([Globals](globals.md)). Its head says its name, its size and where it is saved, and holds
**size of the structure (bytes)**, typed in place (Enter, or a click elsewhere, sets it).

Under it are two columns (one under the other where the column is narrow). On the left is the
field table, one row for each field and for each **gap**, a run of bytes no field names:

- a field: **offset** · **size** · **name** · **type** · **⋯**. The name and the type are typed in
  place; an array is its type with its count, `int [11]`. The size follows the type: any pointer
  is 8 bytes, `int` 4, `int [11]` 44, a structure of the image its own size. It is shown, not
  typed, unless the type gives none (no type, raw bytes, or a type this tool cannot size), and
  then it is typed. **⋯** holds **Split…** (a small dialog asks **split at offset**, an offset
  inside the field: the bytes from it on are a field of their own), **Merge** (with the field
  after it, one field over both, under its name) and **Remove** (its bytes a gap again).
- a gap: a dimmed row, `gap +0x8 · 48 B`, and **+**, which opens the row of a field added there
  in the table, its offset filled; **+ Add a field** under the table opens one at the first gap.
  Its size follows the type typed as a field's does; **Add the field** makes it.

Every input has a label you can see (its column's head, or the words beside it) and a hint on
hover: the name is the field's C name; the type a C type (`int`, `const char *`, `int [11]`); the
size bytes, from the type.

On the right is the evidence of the row selected (click its offset, or a gap):

- its **accesses**, as measured through every instance: who made each (the function), what it
  is (`4-byte read`, `takes its address`) and where (its offset, the instruction's
  address, and the instance it is made through);
- a gap's **proposals**, each with its **Take** and the fact it rests on:
  - each offset an access to an instance begins at: `field_0x8`, 4 bytes, from the widest access
    there (`2 4-byte read/write at +0x8 by fn_16ff0, …`);
  - an address of it that a function passes to a parameter of a known prototype: that
    parameter's type, an array of as many as the gap holds from there. The address fn_16ff0
    passes to sysctlnametomib's `int *mibp` proposes `int mib[11]` over the 44 bytes to the end.

Every change is one edit and one undo step (⌘Z), and is checked as it is made: a field across a
measured access, a type that does not fit its gap (`int [11]` is 44 bytes), a name twice, a field
past the size, each is refused under its row, in a red box that says nothing changed.

Under the table are the structure's **instances**. A field is the structure's, so every instance
has it, and decomp is told the structure once: one change, and the C of every instance follows.

**Edit structure** on a type's card ([The code](code.md#the-cards)), or **Edit the structure** in
Name… ([Globals](globals.md)), opens the Structures workspace at the structure.

## Module state

The Module state workspace holds the module's own data: ranges of the
image's writable memory that its functions read and write. They are named for reading only (in
annotations/, for this image), and never reach a header.

![The range 0x10024 .. 0x1002c: handed out by a function, so it is API too](img/module-state.png)

- The queue has no order and no ready: name things when it helps you read the code. Its groups
  are **Named ranges** (a structure laid over them), **Unnamed ranges**, and **Belongs in a
  header**: a range that a function hands out through its arguments or its return is API too, and
  its **handed out** step makes it the header's structure, so one piece of memory has one name.
  Each row says how many addresses and functions reach the range.
- Next to it are the range's **accesses**, as measured from the instruction stream: each field's
  offset, size and which function reads or writes it.
- Below are the range's steps (the range, handed out, a name for the structure, each field, done)
  and the Fill in of the step shown: **Name the range**, and each field's name, each with its
  source.
