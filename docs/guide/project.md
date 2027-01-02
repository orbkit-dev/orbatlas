# The project

The base PS5 firmware is 13.60 (owner, 2026-12-15). The older 7.00 dump stays in the store;
the synthetic examples and screenshots below still illustrate 7.00.

**Project**, in the top bar (also in the palette), shows what the project is made of and what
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
  many of them are **ready**, **your move**, **later**, and how many libraries they are in, counted
  as the queue groups them when the set is worked on. **Work on it** narrows the Functions queue to
  its functions. **A new set from an application…** is not
  built yet: orbatlas cannot read which functions a program imports, and the button says so.
- **Libraries.** Each library the project measures becomes one header. Its row counts its
  functions, ready, your move, later and not yours (libc's and the system processes'), and **Open**
  makes it current: the Functions queue switches to it and its first function is selected. Opening
  is not an edit and changes nothing on disk. A library the store exports but the project has not
  measured yet says so in its row, with **Measure**, which runs in that row
  ([Jobs](jobs.md)). The legend under the table says what each group means.

### The numbers, counted live

Each library is counted from the session in memory, with your unsaved edits included, as its
Functions queue groups it: a row's numbers are its queue's groups, and a set's are its own queue's.
Nothing is read from generated headers on disk. After an edit, only the edited library is counted
again, one library at a time between the other answers. Meanwhile its row is dimmed and shows its
numbers from before, and a line under the table says which libraries are being counted again.

## What orbsdk gets, what you are looking at, where the files are

- **Result.** Each library's header (`include/orbis/libSceTiny.h`) with how many of its functions
  are ready, the man pages and the website. A header also carries the functions that are not ready,
  with whatever is already settled. **Open a header** opens [Header](header.md), **Review what
  changed…** asks for a pull request to [review](review.md), and **Preview in browser** opens the
  site as it would be written now ([The header and the live preview](header.md#preview-in-browser)).
- **What you are looking at.** The **platform**, the **firmware** your names are for, another
  firmware to **compare to**, and the **SDK level**, each picked in a select, shown in the top bar's
  context line. A project holds PS4 and PS5 side by side: the platform select puts every view on
  the one picked (its measurements, code and `names/ps5/`), as the context line does, and the
  platform you chose last comes back when the project opens. Each platform's firmware is fixed
  when it joins the project: **Add PS5 7.00 to this project** joins a platform the store holds;
  another firmware is only compared with, never named in ([Another firmware](#another-firmware)).
- **Where the files are.** The project's directory and its store, with what the store holds. A
  firmware dump or a title being added runs in its row here, under the store
  ([Jobs](jobs.md)). **Open another project…**, **Add a firmware dump…**, **Point at another
  store…** and **Add a title…** open their dialog in this column's place.

## The dialogs

Each dialog takes the place of the result column, never covers the window, and **Cancel** puts it
away.

![Start a new one: its folder, its store, and the firmware its names are for](img/project-new.png)

- **Open another project, or start one.** The projects you opened recently, each a button; a
  folder to open (`~/…` is below your home; a folder typed relative is below where the window
  started); and to start a new one, its folder, its store and the firmware its names are for,
  picked from those the store holds (`PS4 11.00`, `PS5 7.00`: the platform is picked with it). The
  firmware cannot be changed later, only compared. A new project needs that firmware of the store
  (its `store.needs`), and lists the store's libraries of it as not measured yet. **Create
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

## No project open

Where no project is open, Project says *No project is open*: a project holds your names for one
firmware, and needs a folder of its own and a store with the console's files. **Open a project**
and **Start a new one** open the dialog above. Given no project and with none configured, the
desktop window opens here ([Getting started](getting-started.md)). A project opened becomes the
working directory, and the recent ones are remembered with the platform and firmware they were
looked at.

## Another firmware

The top bar's context line (`libSceTiny · PS4 11.00`) opens, where the project holds two
platforms, the **Platform** to look at (`PS4 11.00`, `PS5 7.00`), and the firmwares the store
holds. On a platform nothing of which is measured yet, Functions says *Nothing of PS5 7.00 is
measured yet* and leads to Project. An edit not saved keeps you on your platform until it is
saved. Where a function's NID is on the other platform too, its step card says how it stands
there: *exported there too, not measured yet*, *measured there too, every fact the same*, or
*measured there otherwise* with each fact that differs. Where the other platform has an entry
of the function, the card says what it holds and offers **Take PS5's entry** (or PS4's): one click
writes it here, recorded as taken from there. Its sources come with it, except those that are of
the other platform alone: a place in an image and a console's run; your note stays, its note
and its *ready* do not come with it. Where your entry has parts of its own, the card says the
take replaces them. A measurement of this platform that disagrees refuses the take, beside the
button, saying what it measures; nothing is taken. Undo takes a take back, and a take is one
unsaved edit. An entry not ready on its own platform is said so (*not ready on PS4*). A take is a
copy: when the other platform's entry changes later, yours stays as it was taken and the card
says *PS4's entry changed since it was taken* with **Take it again**. Once you edit a part of a
taken entry yourself, it is your own. Where the other platform measures every fact the same and has no entry of
its own, the card (and the done card, and the comparison) offers **Same on PS5: take it there**:
one click writes your entry into PS5's names without switching, ready there if it is ready here;
it is one unsaved edit of PS5's file, and Save writes it. What a take, either way, would leave to
read on the platform it writes to is checked once the entry taken is marked ready; until then the
card says *has not been checked yet*. A take always checks it and says what is left, or that
the function's C could not be read there. The queue's search field narrows the
queue by where a function is exported: *every platform*, *PS4 only*, *PS5 only*, *on both*.

**PS4 beside PS5.** Under the platforms, **Compare with** *nothing* or the other platform (*a
library's functions side by side*) puts the library on both in Functions' columns, as another
firmware read is: a banner, *PS4 11.00 beside PS5 7.00*, how many functions are on both, on PS4
only and on PS5 only, and **Stop comparing**; under it each function, marked *the same on both*,
*differs:* with the first fact that differs, *PS4 only* or *PS5 only*, and what each platform
measures of it in short (*PS4 at least 2 arguments, a 32-bit return · PS5 …*). The function
picked shows *What the code measures otherwise* (each fact that differs with its value on each
platform), *What both measure alike*, the other platform's entry with **Take PS5's entry** as the
step card offers it, and its C on both side by side, aligned (**Hide PS5** folds it to one
column). The context line says `· beside PS5`. The palette's **Compare with PS5** (or PS4) opens the same.

The firmwares:

- under **Firmware**, the project's, *the one your names are for*, and each other, *in the store ·
  opens for reading*;
- under **Compare with**, *nothing*, or another, which *marks what differs*;
- *Platform and SDK level are in Project. They change rarely.*, which opens Project.

**Another firmware…** in the palette opens it too. Esc or a click elsewhere closes it.

![Reading firmware 9.00: the dashed banner with Back to 11.00, the functions in 9.00 each marked, and the one picked beside its C at 11.00](img/firmware-reading.png)

**Another firmware, for reading.** Functions shows a dashed banner, *You are looking at firmware
9.00*: your names are for 11.00, they are shown where a function is the same, and nothing can be
named while you look at 9.00; **Back to 11.00** returns. Under it, **Functions in 9.00**, each
marked *the same as in 11.00*, *its measured facts differ*, *not in 9.00* or *only in 9.00*. "The
same" means the measured facts agree: argument count, return, what it calls; the bytes may still
differ. The function picked shows what the code measures otherwise at each firmware, and its C
beside the project's. The context line says `PS4 9.00, for reading`.

![Comparing with 9.00 while working: the code's places that differ, the lines one firmware alone has marked, and the result saying what the code measures otherwise at 9.00](img/firmware-compare.png)

**Another firmware, compared.** While you work in 11.00 with 9.00 compared, the code's head says
*Code differs from 9.00 in* how many places, or that it is the same, with the lines one firmware
alone has marked (*11.00 only*) and the lines alike folded, saying how many; **Show 9.00 side by
side** puts the two in columns, **Stop comparing** ends it. The result says *The same declaration
fits 9.00.*, or what the code measures otherwise there. In the queue each function carries a short
mark: *the same*, *differs*, *not in 9.00*. The context line says `· compared with 9.00`.

A firmware is offered only where the library is measured at it: a project measured at one
firmware offers nothing else to read or compare.

## A set as a filter

![The set tiny worked on: the Functions queue lists the three functions it names, from its two libraries](img/functions-set.png)

**Work on it** for the set **tiny** narrows the Functions queue to its functions, from every library.
The queue's scope says `3 functions of set tiny in 2 libraries.`, and choosing the library there
lists every function of the library again.
