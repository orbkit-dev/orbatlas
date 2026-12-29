# The code

Functions' material column shows the selected function's code. Every token in it can be
selected, and every token has a menu.

## The C and the assembly

![sceTinyPassesSecond on its argument 2's step: every line using it marked, the hint over the code](img/code-argument.png)

The head of the column has **C**, **Assembly**, **Both**, **Manual page** and **Call sites** (also **The C**,
**The assembly**, **The assembly next to the C** and **Every call site of this function** in the palette; [Call sites](#call-sites)). The C is the decompiler's (Ghidra's), told everything you named about the
image, for the header and for reading only: the prototypes, the locals, the structures, the
families of names. When you name something, the C changes with it.

The code shows what the step you are on bears on. On an argument's step every line using that
argument is marked amber, and the line over the code says so: *Highlighted: every place argument 2
is used.* On the name's step the declaration is marked, on the return type's every `return`. After
an edit what it changed is marked green instead: a name, a type or a constant on its own where the
line keeps its shape (*Changed by your last edit: sceTinyLogs at 1 place.*), a line whole where its
shape changed (*… 2 lines.*), and a comment orbatlas writes into the C at its edge, where what it
says changed. The names the decompiler numbers itself (`iVar1`, `uVar3`) renumbered when the C is
decompiled again are no change. While a panel's edit is pending the code is its preview the same
way (see [Rename or retype](#rename-or-retype)).
Under the code a hint says what a right click does there.

![fn_ba0's C, the facts of its code on one line over it](img/code-summary.png)

Over the C is one line of **facts** of its code: the globals it writes, the strings it loads, the
calls after which it may not return, who reaches it (above, sceTinyDeviceSize passes fn_ba0 to
`pthread_once`). Its hover holds all of it, and clicking it lists every fact under it: clicking one
goes to the line it is seen on, or reads the function it names as a call followed is. An internal
function that no call or jump of its library names says so: *No call site in this library calls it
directly* (fn_ba0 above, which is only passed by its address). A call through a pointer is not seen
there, so it says only that no direct one is.

Where the function is the same code as an export of the platform's firmware, that comes first:
*The same code as sceTinyDeviceInit (libSceTinyCopy.sprx), same references* (fn_ba0 above, which
another image exports by that name). The level says how alike they are: **identical** (every call,
string and export it reaches the same), **same references** (the same calls of known functions;
the data it reaches, or a function nothing exports, not shown the same) or **same instructions**
(some call of a known function reaches another one). Clicking the line lists each match, opening
its code where its library is measured, and below identical each reference that differs (*at
+0xb: the function at 0xba0 here, sceTinyDeviceInit there*). A call's card shows the same in a box
of its own. The same code is evidence for a name, never a name: you name the function. On the
step card, the side of the other platform says whether the function's code there is the same
(*the same code there, identical*), read from both platforms' images.

Under the code, once a token is selected, one line says what its name or value rests on, marked
as in the declaration (● yours: goes to the header; ○ not named yet: the decompiler's guess), the
precise words on its hover.

![pl1SObUN+Jg's assembly: addresses, instructions, the strings they load](img/code-listing.png)

The assembly is the function's instructions, each at its address, the cases of a `switch` among them
where its jump table can be read (a note at the jump says where it cannot, and a table that lies among
the instructions is one line), with the string a load reaches
beside it, and each call by the callee's name.

![sceTinyErrnoWrapper's C and its assembly side by side, an instruction clicked](img/assembly-both.png)

**Both** shows the C and the assembly side by side, the material taking the evidence column's
width; a panel open stays open over it. Over the assembly a line says where the arguments arrive (*rdi argument 1, x*). The current
step's places are marked on both sides. A line clicked on either side is outlined, and so are the
instructions it came from, or the line of the C an instruction is in. Right click an instruction
for **Cite it for the current step** (the step's source panel opens with it taken as code you read, as
a line of the C) and **Show it in the C**; a label of the assembly is no instruction, and cannot be cited.

To work with the code:

- **Click** a token to select it. The arrows move the selection (to the previous or next token, or
  the line above or below).
- **Drag** across lines to select them. A bar under them says how many and offers **Copy**, **Cite
  for the current step** and **Show in the assembly**. **⌘C** copies the text as it is shown, and
  **⌘A** selects the whole function.
- Select a line with a `{` or `}` and its match is marked: both braces, and beside the one
  selected a tag saying where the other is, *closes on line 13*; a click on the tag scrolls to it.
  A brace in a comment or a string is not counted.

![Find on its first match of param_2, 1 of 2](img/find.png)

**⌘F** (**Find in the code…** in the palette) opens **Find** over the code. It says which match it is on, *1 of 2*,
marks that one amber and the others dim; **Enter** goes to the next, **Enter** with **Shift** and **↑** to
the previous. It finds in this function; to find a function by name or NID, type it in the palette, and **Find in the whole library…** there opens it on the whole library. **Esc**
closes it.

![Find over the whole library: every line of every function whose C holds 10054](img/find-library.png)

**whole library** searches the C of every function of the library. **Enter** starts it; it runs in
Find's own row, *Finding "10054" in the C of libSceTiny*, with how many functions are read so far
and **Cancel** beside it, and nothing else waits for it. Then the row says how many matches it found
in how many functions, and lists every line holding one under the function it is in. A click on a
line shows that function's C on the match, as a call followed is: your step does not move. The C
read for the search is kept, so a second search, and a function opened after it, are quick. A
function whose C could not be read is not searched, and the row says how many were not.

## The token menu

![A call's menu: Follow it, Keep its card open, Show every call to it, Cite this call, Copy](img/token-menu.png)

Right-click a token, or select it and press Enter, to open its menu. Its head says what it is of
and, for what can be named, where a name given there goes: *a name here goes to the header*, or
*a name here is for reading only*. A sentence says more of it. Its items are in fixed groups,
**Name**, **Go**, **Use** and **Copy**, each with its key or a count on the right and what it does
under it. A name proposed is the first item, on green, *proposed · Enter*: Enter takes it.

- a **call**: Follow it, Keep its card open, Show every call to it (in this function), Cite this
  call for the current step, Copy; a call of an internal function also has Name… and the names
  proposed ([An internal function](#an-internal-function));
- an internal function's own name: Name… and the names proposed;
- a **local**: Rename or retype… (F2), Name only the value used here… (where the local merges
  several values), Split… (Split it into its values…, [Split a local](#split-a-local)), Show every
  use, Copy;
- a **global**: Accept a name proposed for it, Name… (F2) ([Globals](globals.md)), Open it in
  Module state ([Module state](structures.md#module-state)), Show every function that touches it
  (with how many do: [Every function that touches a global](#every-function-that-touches-a-global)),
  Copy;
- a **number** passed to a function of this library: Read it as the name its family proposes,
  Give this value a name of your own…, Open this argument in [Constants](constants.md), Copy the
  value; its head says its value in decimal;
- every token: **Copy the line**, **Copy the function**.

![The menu of param_2, an argument of the function worked on: its step, never a write](img/argument-menu.png)

An **argument of the function you are naming** is named in one place, [its step](steps.md): its
menu accepts its step's proposal, where it has one, or goes to its step (**Go to its step**, F2),
and never writes on its own.

![The menu of a line: cite it for the current step, find it in the assembly, copy it](img/line-menu.png)

Right-click a line away from its tokens, or a selection, for the **line's menu**: **Cite this line
for the current step** opens the step's source panel with the line taken as code you read (the
address of the first instruction it prints), **Show it in the assembly**, and Copy. A line that
prints no instruction (a declaration, a brace) cannot be cited and says so.

An item the token cannot offer there is listed with why (Follow it on a call nothing leads to). In
a library nothing measures the menu says *Naming is off in a read-only library* and offers reading
only: Cite this call and Cite this line stay, as code you read is cited wherever it is read. The
palette (⌘K) finds the same commands by their titles, for the selected token. Esc, or a click
anywhere outside, closes the menu.

An edit of a token that is refused (a name accepted, **F2** on an exported function, which is named
in its steps) is said in a red box under the token, in plain words, with *nothing changed, nothing
saved*. A click anywhere or Esc puts it away. An edit made is said in a strip above the C, with
**Undo** ([Saving](saving.md)).

## Every function that touches a global

![Every function that touches xRam0000000000010068: fn_ba0 writes it, sceTinyDeviceSize reads it](img/touching.png)

A global's **Show every function that touches it** lists, in the floating panel, each
function of the library whose code reads it, writes it, reads and writes it in one instruction, or
takes its address, every access with its width and its instruction's address. The tool reads them
from the code (*measured*); an access it cannot classify is said so, never given a kind. A click on
a function shows its C at that access, as a call followed is. Under the list it says what the
reading cannot see: an address the code computes, so a function not listed may still touch the
global. **Close** or Esc puts the list away.

## The cards

![The call card of sceTinyTakesBuffer, after a rest on the call](img/call-card.png)

Rest the pointer on a call and its **card** opens: the callee's library and NID, its state on the
right (*declared*, *declared by libc*, …), its declaration as it is named for the header, what it
does, the arguments it is given **at this call**, and who says so. A click on the card follows the
call. A function nothing names yet (`fn_ac0`) has a card of its own: *no name yet*, what is known
of it (passed by its address, not exported, and, once its facts are read, that no call site of this
library calls it directly), and that a name there is for reading only. Moving the
pointer away closes the card.

![TinyPair's type card: its fields at their offsets, and where the layout comes from](img/type-card.png)

Rest the pointer on a type and its **type card** opens: its library and size, whether it goes to
the header or is for reading only, its fields at their offsets with the bytes no field names, and
where its layout comes from (names/ for the header, annotations/ for reading only, or a FreeBSD
header laid out by the pinned clang). Rest on a field after `.` or `->` and the card says that
field: its type, offset and size. A field's type is a link to its own card. A type that nothing
describes says so. A click on a structure's card opens the [Structures](structures.md) workspace at
it.

## Follow and Back

![After Follow it: sceTinyTakesMode's C, the banner, and the way back to pl1SObUN+Jg's step](img/followed.png)

**Follow it**, or a click on a call's card, shows the callee's C. **Your step does not move**: the
step card and the evidence stay on the function you are naming, and a banner says so, *You followed
a call. Your open step is still name of pl1SObUN+Jg*, with **Back to my step**. Under it the
function read is said, its library, its group and what is left of it, with **Work on this one
instead**, which makes it the function you name. The head of the code shows **← Back** (**Back to
where you came from**, ⌘[ or Alt+←) and the way you followed. A call that lands in a library nothing measures shows a
neutral dashed banner, *Read only*, and why: reading there is a normal thing to do. An
instruction of code followed into another library, read only or measured, cited for your step
(**Cite it for the current step** in the assembly's menu, **Cite this line** or **Cite this
call** in the C's menus, or the line selected while the source panel's *Code you read* is chosen; a
line of the C cites its first instruction's address, and one that prints none says so) is read in
that library's image: the source names its image,
`{"kind": "reading", "image": "libSceTinyUnmeasured.sprx", "at": "0x540"}`, and the panel says so
(*libSceTinyUnmeasured.sprx, where the line is read*), never the image of the function you name.

A function no call leads to (one only the module's start-up code calls, say) is opened by its
address: type `fn_ba0` or `0xba0`, or any address inside it, in the palette, and **Open fn_ba0
in …** reads it the same way, its C, its assembly, **Both**, its call sites and the facts line,
your step where it was ([The palette](README.md#the-palette-the-keys-and-the-shortcut-sheet)).
Nothing is written by opening it.

## Call sites

![sceTinyTakesPath's call sites: how many each source holds, then each site with what the measurement records there](img/call-sites.png)

**Call sites**, the last choice of the head (**Every call site of this function** in the palette),
lists every place that calls the function you are naming: in **its own image**, in **the other
libraries** of the store, and in each caller corpus of the store, a **retail title** (a game's
`eboot.bin` and its modules) or **Sony's applications**. The list is read when you first click
the tab, never when the function opens, from what the measurement records; nothing is decompiled
for it. Its first line says how many sites there are and how many each source holds, and each
source is a group with its count before its rows.

Each row is a site: the function it lies in (a person's name in its own image, the export's name in
a library of the project, else `fn_<address>`), the call's address on the right, and under it the
image (and the title), then what the measurement records there:

- where a run reached the site, how the caller used the result (*result read as 32 bits*,
  sign- or zero-extended, as an address, written over unread, returned unread, another call first)
  and each argument the caller set, counted from 1 (*argument 1 written at 0x14 (64 bits), an
  address*), and whether the site counts for the argument count;
- where none did, why: the site is no direct call (a jump whose return is the caller's, an address
  taken), it lies in no function the image lists, nothing measured the library's callers there, or
  it was **left out**, its run having read a word a relocation the measurement could not apply
  leaves unwritten. A site is never dropped. An image of a source the measurement did not run (a
  relocation of it lands nowhere) is named in its group's note, its calls not known.

**Find a call site** narrows the rows by the caller, the image, the title, the library or the
address; the groups still say how many sites each holds. A long list (thousands of sites of
libkernel's functions) draws only the rows in view.

![A site of retail title CUSA99999 clicked: its caller's C beside its assembly, at the call, read only](img/call-sites-caller.png)

**Click a site** to read its caller. Only that function is decompiled, when you click, and it is
kept: a second click is at once. Its C opens beside its assembly (**Both**), at the call, as a call
followed is: your step does not move, **← Back** returns, and Follow works in it as in any code. A caller in a library of the project opens as that library's function. A caller
in a corpus is a title's or Sony's application, and its code is **read only**: the dashed banner
says whose it is, and nothing of it is named or annotated, nor saved into the project. What the
libraries name still applies to its calls into them (the names, the prototypes, the types and the
families of names), so a game's C reads its `sce*` calls as you named them; its own functions and
locals stay the decompiler's. Its code is read from the store's corpus (`atlas-cli store
add-callers`) and never leaves your machine.

A line of a corpus caller can be **cited** as evidence for the step you are on, as any line of code
can: right-click it for **Cite this line for the current step** (or select it while the source
panel's *Code you read* is chosen). The source written names the corpus, its image and the line's
address, `{"kind": "reading", "corpus": "cusa-99999", "image": "eboot.bin", "at": "0x3a"}`,
and the panel says the image is the title's (*eboot.bin of CUSA99999, where the line is read*):
never the library's image, whose address it is not. Nothing of the title's code is written, only
where to look. The panel, and `check` after it, hold the source to the store: the corpus must be
one the store holds, the image one of its images, the address in its code. A step whose source
takes no code you read says that a title's line cannot be cited for it. A step that takes a call
site offers each site of the list as one, its corpus with it.

In a corpus caller, **Follow it** (from the token's menu, a click on the call's card, or the
palette) goes where the call goes: a call of one of the image's own functions (`fn_<address>`)
opens that function's C and assembly in the same image, read only, decompiled when it opens and
kept as a caller is; a call of an import opens the function of the library that exports it, as
Follow does from a library's code. **← Back** returns to the caller. The first time a large
image's caller opens, its facts are read from the whole image (seconds); a Follow asked meanwhile
says *Loading…* in the status line and goes once its answer is in.

A corpus caller's C is kept across runs of the app, in `~/.cache/orbatlas-c/` (one file per
function, by its image's sha256 and its address), written as soon as it is decompiled (and, where
that failed, when the app closes). The next time you open that caller its C is there at once.
Where something the libraries give its image has changed since (you named a function it calls,
gave a prototype, a type, a family of names), the kept C is still shown, with a quiet *Names changed since;
decompiling again.*, while it is decompiled again in the background; the new C then takes its
place. A C kept by another build of orbatlas (another decompiling code) is never shown: it is
decompiled again. A file of that directory that does not read is ignored, and the project's notes
say so once. That directory holds a game's or Sony's code: it stays on your machine, and is never
put in a project, orbdata or any repository. A library's own C is not kept: it is decompiled again
in each run.

## A function passed by its address

![fn_ac0, passed by its address, not called here](img/passed.png)

A function the C passes by its address, rather than calls, is shown like a call. Its menu has
Follow it, Name… (an unexported function's start is named for reading only) and Copy. Its card is
marked *passed by its address, not called here*.

## An internal function

A function the image does not export (an *internal* function) is shown as `fn_<address>` until a
person names it: `void fn_ba0(void)`. It is named and typed for reading only (in annotations/),
keyed by its address in this image, and nothing of it reaches a header or the site.

- Its name in its own C, a call of it, or its address passed has **Name…** in the menu. Below it
  is a **Take** for each name its code proposes, each saying the fact it rests on:
  - an export runs it once: `<the export's words>_init`, when the export passes it to
    `pthread_once` (the other exports that do the same are counted);
  - it opens a path: `open_<the path's last part>`, when it calls `open` on a string, or on the
    path `snprintf` writes from one;
  - it writes a global a person named: `set_<global>`.

  Take is one edit, sourced by a reading of the image where its fact is.
- **Name…** (**F2**, or in the palette) opens the same panel for the function
  under the selection, or for the internal function shown when nothing that can be named is
  selected.

The **Name this function** panel, in the floating panel, has:

- the **name**, and the Takes;
- the **description**, what you read the function doing. It needs a source: code you read,
  a console run, a FreeBSD page or a Sony string. You can describe it before choosing a name;
- the **prototype**: what it **returns**, and its parameters, each a type and a name (**+
  parameter** adds one, **remove** takes one away). The measurement measures exports, so it gives
  no upper bound of an internal function's parameters: the panel says so, with any flows from
  exports that reach its arguments, which give a lower bound at most;
- the **source** of the choice.

**Apply** writes the name, prototype and description in one edit. Clear the description to
remove it; Undo takes back the whole edit. The description appears over its C, in its summary,
in the functions list and in its call cards. Hover its own name, a call or its address passed
to see the description with its source. It is for reading only: nothing of it reaches a header,
manual page or site.

decomp is told the prototype, so the
function's own C and every C calling it show its parameters' names and types, and the call card
says *not exported, typed by a person*. The name shows at once in the C, the assembly, the summary
card's *reached by*, the call cards and the functions list.

## Rename or retype

![Rename or retype on iVar1: its name, its type and quick picks, the source](img/customize.png)

**Rename or retype…** (F2) on a local opens its panel in the floating window, over the columns
(see [the screen](README.md)): the C and the result stay usable under it. It says what the local is (a register written at an address, a
stack slot, how many lines use it), then:

- the **name**;
- the **type**, typed (an array as `char [32]`) or one of the **quick picks**, or **a structure…**,
  which makes a new structure of the image in place: its name and size, **Make it and use it**;
- the **source** of the choice, *you: code you read, …*; **change** opens the source panel in the
  same window.

![A name typed: the code is the preview, the lines Apply would change marked green](img/local-preview.png)

What you type is tried on the decompiler as you type, and **the code itself is the preview**: it
shows the C as Apply would make it, the lines that would change marked green, and the panel counts
them (*3 lines change*). Nothing is saved before Apply. A name or type refused is said under the
field that caused it as you type, Apply waits and says why (*fix the name first*), and what you
typed is kept, the code unchanged.

**Apply** (Enter) writes the change for reading only (into annotations/, for this image), and the
lines it changed stay marked. **Cancel**, **Esc** or the window's **×** closes the panel.
Where the decompiler merged several values into one local, **Name only the value used here…** names
one of them and leaves the others (its panel offers to name all of them at once in the split).
**Show every use** marks every line of the function that uses the local.

## Split a local

![fn_da0's stack slot: its split panel beside the C, opened by Split…, two ranges, each its span and inferred type](img/split.png)

Decomp often keeps two variables of the source in one local: a register reused for a second value,
or a stack slot reused for a second purpose. **Split…** in a local's menu (or in the command
palette, on the local selected) opens its **split panel** in the floating window;
selecting or clicking a local opens nothing. **Cancel** or **Esc** closes it. Everything in it is
read from the function's instructions, never from the C's text:

- a local in a **register**: each **definition**, the address of the instruction writing it and
  what it writes (a global's field such as `g_trcmem_total.name`, a call's result such as
  `_getprogname()`, a constant), with each of its **uses** under it: a call it is given to and as
  which argument (`sysctlnametomib`'s argument 1), or a line of the C. Where a known prototype says
  so,
  the type its uses give it is shown beside;
- a **stack slot**: its **ranges** between redefinitions, each with its address span, the
  instructions using it, and the type its uses give it: passed as `size_t *` to
  `sysctlnametomib`, as a buffer of 32 bytes to `snprintf`, written by `ioctl`'s `_IOR` size. The
  calls its address is passed to are listed.

Each definition is a group of its own, *Value 1*, *Value 2*, each range *First use*, *Second use*
with its span, *type proposed* where its uses give one. Give each a **name** and a **type**.
Definitions given one name are one variable; ranges given names are the boundaries you approve.
The lines that print the local are marked green as what the split changes. **Apply the split** writes all of it,
for reading only, in one edit, which one Undo takes back, and closes the panel.

How the C follows:

- a definition decomp keeps in a register is split by decomp itself: it gets its own declaration
  and is used under its name from that value on. Definitions sharing a name are declared once;
- a definition decomp keeps in no register (a global's value it copied) and every range of a stack
  slot are shown by their names **by the display only**: decomp still keeps one variable there.
  The C renames the tokens of each range's instructions and declares each range's variable under
  the slot's, `size_t mib_len; /* asStack_48 from … to …: display only */`; the token's menu says
  it is display only. Every line keeps its instructions.

There is one **Split…**: it picks the right kind of split, a register's values or a slot's
ranges. A stack slot whose address is taken says so in its panel: its ranges are named by the
display, or a union type serves it.

## What the compiler inserted

![sceTinyCanary: the stack protector folded into one line](img/canary-folded.png)

Code the compiler inserted, and that nobody wrote, is folded into one line that says what it is and
how many lines it folds, all of them in the code: `▸ the compiler's stack protector · 6 lines
folded`. The calls and the return around it are kept. Click the line to show what it hides, and
click again to fold it.

![The compiler's folded code shown: every fold open](img/canary-compiler.png)

**The compiler's folded code**, in the palette, opens every fold at once. Choose it again to fold them all.
The canary's local is labelled `canary (compiler)` in Rename or retype.

## How constants and globals read

The C says what a value means where the data can tell:

- A constant passed to a parameter whose type is a character (a `char`, or the `int` of a character
  function such as `strchr` or `memchr`) is shown as a character literal: `strchr(p,'.')`, not
  `strchr(p,0x2e)`.
- A constant passed to a parameter a family of names applies to ([Constants](constants.md)) is
  shown by the family's names: `open(path,O_RDWR)`, not `open(path,2)`. Flags are OR'd by their names, and a
  value no name covers stays a number.
- A value of a set returned, assigned or compared where the variable is of the set's type reads by
  its name, with no cast to the base: `if (SVar5 != SCE_TINY_STATUS_RUNNING)`, not
  `if ((int4)uVar5 != 1)`. The decompiler is told each set as an enum of its base's size. A set of
  flags combines its names where the decompiler shows an OR; a value no name has stays a number.
- Sony's error codes read by their names wherever the C prints one as a constant, whatever the
  variable's type: returned, assigned to any local, compared, passed (`uVar2 =
  SCE_TINY_ERROR_ONE;` where decomp printed the code's number). The names are read from your
  store, at run time, once per firmware: every enum named `ErrorCode` of the shell's assemblies
  (`*.dll.sprx` in `system/common/lib` on PS4, `system_ex/common_ex/lib` on PS5), each member an
  SCE error code (the top bit set, a name of `SCE_`). A value two enums name differently reads by
  the shell's own table's name (`Sce.Vsh.Common.ErrorCode`), then the system library's
  (`Orbis.Sys.ErrorCode`), then the first assembly's by its path; the token's menu says the number,
  where the name was read and its other names. A code no enum names stays a number, and a store
  with no such assembly changes nothing. Nothing of the table is written anywhere.
- A global that nothing writes, in the image's initialised data, whose value is relocated to an
  address of the image, is shown with what it points at: `/* → "a string" */`, `/* → a function */`
  or `/* → &` an address `*/`. A pointer that is a field of a structure is shown so after the
  field: `trcmem_total.name /* → "vm.ps4dev.trcmem_total" */`.

- A structure of this image's, for reading only, reads by its fields. Bytes no field names are shown as
  `field_0x8`, after their offset, and an address inside an instance where no field begins as
  `(char *)&g_trcmem_total + 0xc`: the offset's menu says where it is and what decomp printed
  (`g_trcmem_total.field_0x8 + 4`). Once a field begins there, the C shows it by its name:
  `sysctlnametomib(pcVar5,g_trcmem_total.mib,asStack_48)`.

Each of these is display only. The token keeps its value, and its menu's head says the number and
what the reading rests on.

## Code in floating windows

A call's menu offers **Follow in floating window**; **Open in floating window** keeps the
function currently read beside the main view, including after Follow. An access list offers
**Open in floating window** beside each instruction. Open several to compare occurrences.
Each window says its function, library and address. Drag its head to move it; drag an edge or
corner to resize it. Closing one changes neither another window nor the main view.

Each window keeps its own C/Assembly choice, token selection and Follow/Back history. To name
something, cite a line into a step or use **Work here**, choose **Open in main view** first.
This swaps the readers: the window's function moves to the main view and the main view's
function moves into that window, with their reading choices and selections. The step being
worked on stays until you choose **Work here** in the main view.

A C++ symbol keeps its mangled spelling in the C and assembly. Its call hover card,
kept call card and summary show the readable spelling beside it, for example
`_ZdlPv` with `operator delete(void*)`. This is display text, not a rename or a
prototype choice. A symbol that cannot be demangled gets no extra text.

A slot may also take an image's union type in **Customize variable**, for example
`union Scratch`. Define its alternative members in
[Module state](structures.md#a-stack-slot-used-for-several-things): each begins at zero, and
decomp reads the slot through those members. This is useful when its address is taken and the
same bytes serve as a counter, a path buffer and an ioctl output at different points.
