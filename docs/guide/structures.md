# Structures and module state

Two workspaces hold structures, and a structure is in one of them, never both:

- **Structures** holds the **API structures**: the structures functions take or return through
  their arguments. They are declared in the library's header, so everything listed there goes
  into a header.
- **Module state** holds what only helps you read this image: its own structures, its named
  globals, and the ranges of its memory the code touches. Nothing there reaches a header.

## Structures

The queue lists the API structures of the library (**Show the structures of**) in its groups
(Conflicts, Your move, Later, Ready), each row saying what is left of it: `left: a name, then
everything`, `left: the field at +0x08`. One with no name yet is listed by its function and
argument (`pl1SObUN+Jg · argument 1`) until a structure is named for it.

![TinyObject: its bytes, its fields, the header it gets, and its next step](img/structures-api.png)

- In the material column is the structure's **layout**: its bytes as the code touches them, eight
  to a row, `R` read, `W` written, `·` no code touches it, each field in a shade of its own, the
  bytes the step is about outlined. Under it is the **field table**: each field's offset and bytes
  (measured, never typed over), its declaration, and what the code does there.
- In the result column is the structure as **libSceTiny.h** declares it now, the line the step is
  about marked, its `_Static_assert` lines folded on screen. Under it is the **next step**, one
  question with the proposal, who says so, and what the header gets after it, then **All steps**:
  its name, its size, each run of bytes (one field or two), each field, and ready.
- The evidence column holds what bears on the step: each access, who makes it and where. Click
  one to open the code that makes it.

Offsets and sizes are measured: only names and types are yours, and a type must fit the bytes it
is laid over.

### A field's menu

![TinyObject's field at +0x08, its menu open](img/structures-menu.png)

Right-click a row of the table, or a byte, for the field's menu: **Shape**: **Split somewhere
else…**, **Join with the bytes before it**, **Add a field after it**; **Name**: **Name and type
it…**, **Take the name away**; **Go**: **Show the code that touches it**. Moving or resizing is not
offered.

![The field at +0 named in its panel, a type that does not fit it refused beside it](img/structures-field.png)

**Name and type it…** opens its panel in the floating window: its name, its type, the source,
**Apply**. A type that does not fit is refused under it, with the type that fits (**Use
uint32_t**), and nothing changes.

### What kind of structure is it?

![What kind of structure TinyObject is, one answer chosen](img/structures-kind.png)

**What kind is it?** asks one question with its answers as cards, each saying what it means and
the line of the header it gives: a structure its callers see (its fields declared), or opaque
(callers only pass a pointer to it, and the header names it and nothing more). **Mark it unsure**,
in any field's menu, says the structure is not settled yet; **Not unsure any more** takes it back.

## Module state

The Module state workspace holds the image's own data, named for reading only (in your reading of
this image). It has no order and no ready: name things when it helps you read the code.

![What Module state lists, its queue open](img/module-state.png)

Its queue has four groups:

- **Structures**: the structures you laid over the image's data, each with its size and how many
  globals are instances of it;
- **Named globals**: each with its address and what it is;
- **Unnamed ranges**: memory the code touches that has no name yet. Open one when you meet it in
  the code;
- **Belongs in a header**: memory an exported function hands out a pointer into, so callers see it.

### A structure of this image

![This image's TinyPair, its second field being retyped int in its panel](img/structures-image.png)

A structure of the image is a type: any number of globals are instances of it, each with its own
name ([Globals](globals.md)). Its bytes and its field table are drawn as in Structures, and the
result is the C of the image as you will read it. Click a field to rename or retype it: its panel
opens in the floating window, its size from the type (any pointer is 8 bytes, `int` 4). A typed
edit is recorded as your reading of the code unless you change the source. A field's menu holds
**Rename or retype…**, **Split it at…**, **Join with the field after it** and **Take the name
away**.

What the tool proposes here is optional: **Accept** and **Dismiss** are equal, and a proposal
dismissed stays dismissed, for you, until a new measurement. Bytes no field claims and no code
touches, through any instance, that only round where they begin up to a multiple of 8, 4 or 2
(the next field's offset, or the structure's size) are proposed as padding: `uint8_t [N]` under
the name the bytes get from their offset in hex (`pad_34`), the measurement its source. **Mark as
padding** takes it, **Leave them untouched** leaves them as they are; the C does not change. A
proposal of padding is listed by its bytes: `4 untouched bytes at +0x34`.

**Edit structure** on a type's card ([The code](code.md#the-cards)), or **Edit the structure** in
Name… ([Globals](globals.md)), opens Module state at the structure.

**Rename the structure…** renames it in its panel, every instance with it. **Remove the
structure…** asks first, in the result: a structure no global is an instance of goes alone (**Remove
it**); one globals are instances of lists them by name and address, and its button says they go
with it (**Remove it and tiny_state**), their bytes unnamed again. A structure a local, a field or a
variable is typed by is refused, naming them: retype them first. **Keep it** changes nothing, and
Undo brings a removed structure back with its instances, in one step.

![TinyLeft, 25 bytes with no field and no instance, asked to be removed](img/module-state-remove.png)

### A named global

A global you named is its name, its bytes and what it is: one value of its type, or an instance of
a structure (shown with the structure's table). **Rename or retype the global…** opens its panel:
its **name** and its **type**, written in one edit. A structure of this image as the type makes it
an instance of that structure; any other type makes it a variable of its own, a pointer to a
structure among them (`struct TinyPair *`, the structure laid out or not yet), its bytes from
the type. **Take the global's name away** removes its name and type in one edit, its bytes an unnamed
range again; the structure an instance was of stays, to be removed on its own.

A structure made with the global that points to it has no instance: the queue says *0 instances,
pointed to by g_ime_dialog_context*, and the structure *size not known yet* until a size is given
or its fields say how far it reaches. **Add a field…** names one at an **offset** you type, its
**name**, **type** and **size**, in one edit, its source the code read at the pointer. Its fields
are named most easily from the C ([A field read through a pointer](globals.md#a-field-read-through-a-pointer)).
An instance of a structure with no size is refused: give it one first.

An array of a structure is held to the code that goes over it by an index: the structure is as large
as the code's step, and the refusal says the step where it is not. How many elements there are is
your choice. The message and the panel say what the number rests on, the end of a loop or a guard
that bounds the index, or that it is unknown.

![TinyHandleState, pointed to by atlas_variable, given a field at +0x8](img/module-state-pointed.png)

![tiny_handle retyped a pointer to TinyPair in its panel](img/module-state-global.png)

### A range with no name

![0x10030 to 0x10040: one question with three answers](img/module-state-range.png)

A range is bytes that functions touch side by side, with no name yet. Its question has three
answers: **One structure** (a structure and a variable of it, named in one edit), **Two separate
things** (cut where the second begins; each half is a range of its own to name), or **A single
value** (one number or pointer with no fields). A structure is laid only where its size is a
multiple of its fields' alignment, and says so when it is not.

### Memory that belongs in a header

![0x10024 to 0x1002c: a function hands this memory out](img/module-state-header.png)

Memory an exported function returns a pointer into is part of what the library offers. Its card
says so, and what moving it to Structures means: it gets a definition in the library's header,
every field needs a source before it is ready, and the names you gave for reading come along as
proposals. **Move it to Structures** moves the structure you laid where the function's pointer
points: Structures gets it under its name, bound to the layout measured of what the function
returns, and the function's return type becomes a pointer to it, the measurement its source. Each
field's name and type you gave for reading is proposed there, with the source you gave it, and
still needs your OK. The card then says the memory is a structure in the header, with **Open in
Structures**. Where the tool cannot move it yet (nothing laid there, a function with no name, a
measurement older than return layouts), the button waits and says why.

### A stack slot used for several things

An image type can be a **union**: several named readings of the same bytes. In Module state,
open the image's type, choose **Rename the structure…**, then **Make a union**. Add its members
with **Add a field…**. The offset stays at zero; each member has its own name, type and evidence.
Its size comes from its type where known, and the union's size is the largest member. Click a
member to rename or retype that member alone. **Take the name away** removes that member.
Splitting and joining members are unavailable because their bytes overlap.

For example, define `Scratch` with `count` (`size_t`), `path` (`char [32]`) and `size`
(`uint64_t`). In the slot's **Customize variable** panel, choose or type `union Scratch`.
Decomp can then show `scratch.path` where a character buffer is passed and `scratch.count`
where the counter is used. A global can also be an instance of the union.

For a stack slot already typed with a union, the image type's field table offers additional
members from the slot's uses: a character buffer's length from its call, an ioctl output's size
from its command, and a scalar's access width. Each proposal keeps its instruction span and why
that type was proposed. Accept it or type your own name and type; the proposal does not change
the annotation until you accept it. All these types stay in annotations/ for this image and
reach no header.
