# The project

**Project**, in the top bar (also **View > Project**), shows what the project is made of and what
it gives orbsdk. It lists nothing in a queue: its sets and libraries fill the material, and what
orbsdk gets, what you are looking at and where the files are fill the result column on the right.

![Project: where you left off, the sets and the libraries counted, what orbsdk gets](img/project.png)

## The sets and the libraries

- **Pick up where you left off.** The function you worked on last, its library, the set the queue
  is narrowed to, and what is left of it. **Continue** (or **Enter**) goes back to its steps.
- **The measurements' card.** When measured/ was made with another measuring digest than the one
  this orbatlas has, a card says so: your names and sources are not affected, but a measured fact
  may be out of date. **Regenerate measurements** runs in the card ([Jobs](jobs.md)); **show the
  two build digests** says which two. Any other note of opening the project is a card of its own.
- **Sets.** Each set (the functions one application needs) with how many functions it has, how
  many of them are **ready**, **your move**, **later**, and how many libraries they are in. **Work
  on it** narrows the Functions queue to its functions. **A new set from an application…** is not
  built yet: orbatlas cannot read which functions a program imports, and the button says so.
- **Libraries.** Each library the project measures becomes one header. Its row counts its
  functions, ready, your move, later and not yours (libc's and the system processes'), and **Open**
  makes it current: the Functions queue switches to it and its first function is selected. Opening
  is not an edit and changes nothing on disk. A library the store exports but the project has not
  measured yet says so in its row, with **Measure**, which runs in that row
  ([Jobs](jobs.md)). The legend under the table says what each group means.

### The numbers, counted live

Each library is counted from the session in memory, with your unsaved edits included, by the same
code that writes the site's numbers. Nothing is read from generated headers on disk. After an edit,
only the edited library is counted again, on a thread of its own. Meanwhile its row is dimmed and
shows its numbers from before, and a line under the table says which libraries are being counted
again. The window stays responsive the whole time.

## What orbsdk gets, what you are looking at, where the files are

- **Result.** Each library's header (`include/orbis/libSceTiny.h`) with how many of its functions
  are ready, the man pages and the website. A header also carries the functions that are not ready,
  with whatever is already settled. **Open a header** opens [Header](header.md), **Review what
  changed…** asks for a pull request to [review](review.md), and **Preview in browser** opens the
  site as it would be written now ([The header and the live preview](header.md#preview-in-browser)).
- **What you are looking at.** The **platform**, the **firmware** your names are for, another
  firmware to **compare to**, and the **SDK level**: yours, shown in the top bar's context line. The
  firmware is fixed when the project is made: another firmware is only compared with, never named
  in.
- **Where the files are.** The project's directory and its store, with what the store holds. A
  firmware dump or a title being added runs in its row here, under the store
  ([Jobs](jobs.md)). **Open another project…**, **Add a firmware dump…**, **Point at another
  store…** and **Add a title…** open their dialog in this column's place.

## The dialogs

Each dialog takes the place of the result column, never covers the window, and **Cancel** puts it
away.

![Start a new one: its folder, its store, and the firmware its names are for](img/project-new.png)

- **Open another project, or start one.** The projects you opened recently, each a button; a
  folder to open; and to start a new one, its folder, its store and the firmware its names are for,
  picked from those the store holds. The firmware cannot be changed later, only compared. **Create
  the project** makes it. A directory that is no project, one that is a project already, or a store
  that is not there is refused under its field, and nothing changes. Leaving the current project
  asks about unsaved edits first.

![Another store checked: the firmware this project is for is not in it](img/store-check.png)

- **Point at another store.** What the folder holds is read as you type it, and nothing changes:
  each firmware it has, and whether the project's own is among them. A store without the project's
  firmware cannot be used, and says why; one with it offers **Use this store**. Until a store passes
  this check the project keeps the one it has (**Keep ../store**). Adding a dump to the store
  checked is not offered: a dump is added to the project's own store.
- **Add a firmware dump** and **Add a title**: see [Jobs](jobs.md).

## A set as a filter

![The set tiny worked on: the Functions queue lists the two functions it names](img/functions-set.png)

**Work on it** for the set **tiny** narrows the Functions queue to its functions. The queue's scope
says `2 functions of set tiny in libSceTiny.`, and choosing the library there lists every function
again.
