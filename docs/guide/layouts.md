# Layouts and module state

## Layouts

The Layouts tab, behind the C, holds the **API structures**: the structures that functions take or
return through their arguments. They are named in names/ and declared in the headers.

![TinyObject: its definition, its steps, and the Fill in of its last filler](img/layouts.png)

- On the left is every structure an argument or a return points at, keyed by its function and
  argument until a structure is named for it, each with its progress. Click one to select it.
- On the right is the structure's **definition** as the header declares it now, its
  `_Static_assert`s included, marked measured, sourced or unsourced.
- Below the definition are its **steps**: the structure's name, its **size** (from a measurement:
  nothing typed settles it), each run of bytes no access reaches (a **filler**), each **field**,
  and **ready**.
- **Fill in** for the step shown. A field takes a name and a type, each with its source. A filler
  can be split where an access begins or ends (**Split at +16**), merged into the filler beside it
  (**Merge into filler**), or a field removed (**Remove the field**). Proposals have their own
  Take. Each field's source is a chip under the form.
- **Evidence for it**: the findings that settle the step, such as a console run that filled the
  structure twice.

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
