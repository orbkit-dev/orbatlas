# The code

Functions' material column shows the selected function's code. Every token in it can be
selected, and every token has a menu.

## The C and the assembly

![fn_ba0's C, under its summary card](img/code-summary.png)

The head of the column has **C**, **Assembly** and **Manual page** (also **View > The C** and
**View > The assembly**). Under it are **back**, then what the code is: `the decompiler's C`, the library
and the function, and a mark saying how far the function is ([The steps](steps.md)); its hover
says what the declaration rests on. The C is the decompiler's (Ghidra's), told everything you named
about the image, for the header and for reading only: the prototypes, the locals, the structures,
the families of names. When you name something, the C changes with it.

![pl1SObUN+Jg's assembly: addresses, instructions, the strings they load](img/code-listing.png)

The assembly is the function's instructions, each at its address, with the string a load reaches
beside it, and each call by the callee's name.

To work with the code:

- **Click** a token to select it. The arrows move the selection (to the previous or next token, or
  the line above or below).
- **Drag** to select text. **⌘C** copies it as it is shown, and **⌘A** selects the whole function.
- **⌘F** (**Edit > Find…**) opens a find bar over the code, which counts what it finds. Esc closes it.
- Select a line with a `{` or `}` and its match is marked: both braces, the matching line, and a
  faint guide down the block. A brace in a comment or a string is not counted. Where the match is
  scrolled away, the gutter names its line (`▾ line 43`); a click scrolls to it.

## The summary card

Above the C is the function's **summary**: facts read from its code, each a link. Click the
summary's title to fold it.

- **globals written** (from measured/), each with the addresses that write it;
- **strings** the function loads, each with where it is loaded;
- **may not return**: a call after which the compiler put no return (`exit` above);
- **reached by**: the functions of this image that call it, or that pass it to another function
  (above, sceTinyDeviceSize passes fn_ba0 to `pthread_once`).

Clicking a string or a global selects its line. Clicking a function follows to it, and **back**
returns.

## The token menu

![A call's menu: Show the declaration, Follow it, Copy](img/token-menu.png)

Right-click a token, or select it and press Enter, to open its menu. The menu offers what can be
done with that kind of token, each item with what it would do in small type:

- a **call**: Show the declaration (the call card), Follow it, Copy; a call of an internal
  function also has Name… and its Takes ([An internal function](#an-internal-function));
- an internal function's own name: Name… and its Takes;
- a **local**: Rename or retype…, Name this value only (where the local merges several values),
  Split… and Split here ([Split a local](#split-a-local)), Show every use, Copy;
- an **argument of the function you are naming**: Accept its step's proposal, **Go to its step**
  (F2), Show every use, Copy: its name and type are set in one place, [its step](steps.md);
- a **global**: Name…, a **Take** for each name proposed for it ([Globals](globals.md)), Copy;
- every token: **Copy line**, **Copy function**.

What an item would do is said in plain words: *for reading only* where its name stays in this
image's annotations/ and never reaches a header, *goes to the header* where it does.

The **Token** menu in the menu bar holds the same commands for the selected token. Esc, or a click
anywhere outside, closes the menu.

Something a token's menu cannot do there, or an edit of it that is refused (a Take, Follow it on a
call nothing leads to, **F2** on an exported function, which is named in its Steps), is said in
a red box under the token, in plain words, with *nothing changed, nothing saved* where it was an
edit. A click anywhere or Esc puts it away. An edit made is said in a strip above the C, with
**Undo** ([Saving](saving.md)).

## The cards

![The call card of sceTinyTakesBuffer, after a rest on the call](img/call-card.png)

Rest the pointer on a call and its **call card** opens: the callee's library and NID, its
declaration as it is named for the header, where that comes from (its hover holds the precise
words), and a badge for how far it is: *declared*, *measured*, *not named yet: the decompiler's
guess*, …. A click on
the call follows it. Moving the pointer away closes the card.

![TinyPair's type card: its fields, their offsets, types and sizes, and where the layout comes from](img/type-card.png)

Rest the pointer on a type and its **type card** opens: a structure's fields in order, with offset,
type and size, its size, and where its layout comes from (names/ for the header, annotations/ for
reading only, or a FreeBSD header laid out by the pinned clang). Rest on a field after `.` or `->`
and the card shows that field: its type, offset, size and structure. Each type on a card is a link
to its own card. A type that nothing describes says so. A structure that goes to the header, or one
of this image's for reading only, has **Edit structure**, which opens the
[Structures](structures.md) workspace at it.

## Follow and Back

![After Follow it: sceTinyTakesMode, with back to pl1SObUN+Jg](img/followed.png)

**Follow it**, or a click on a call, opens the callee's C and selects it in every view. The head
of the code then shows **← back to** the function you came from, and the path you followed. **⌘[**
(**Go > Back**) does the same.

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
- **Token > Rename…** (**F2**, or *Rename* in the palette) opens the same panel for the function
  under the selection, or for the internal function shown when nothing that can be named is
  selected.

The **Name this function** panel, in the evidence column's place, has:

- the **name**, and the Takes;
- the **prototype**: what it **returns**, and its parameters, each a type and a name (**+
  parameter** adds one, **remove** takes one away). The measurement measures exports, so it gives
  no upper bound of an internal function's parameters: the panel says so, with any flows from
  exports that reach its arguments, which give a lower bound at most;
- the **source** of the choice.

**Apply** writes the name and the prototype in one edit. decomp is told the prototype, so the
function's own C and every C calling it show its parameters' names and types, and the call card
says *not exported, typed by a person*. The name shows at once in the C, the assembly, the summary
card's *reached by*, the call cards and the functions list.

## Rename or retype

![Rename or retype on iVar1: its storage, its name, its type and the source](img/customize.png)

**Rename or retype…** on a local opens its panel where the evidence was, beside the C and the
result (the queue folds for it):

- the **storage** decomp measured;
- the **name**;
- the **type**, picked from the types the image knows, or **a new structure…** laid over the local;
- the **source** of the choice, and **the C after** the change, tried before it is applied.

**Apply** writes the change for reading only (into annotations/, for this image). A change refused
is said under the field it is about, and the panel stays open with what you typed. **Cancel**,
**Esc** or its **✕** closes it, and the evidence comes back. Where the
decompiler merged
several values into one local, **Name this value only** names one of them and leaves the others.
**Show every use** marks every line of the function that uses the local.

## Split a local

![fn_da0's stack slot: its split panel beside the C, opened by Split…, two ranges, each its span and inferred type](img/split.png)

Decomp often keeps two variables of the source in one local: a register reused for a second value,
or a stack slot reused for a second purpose. **Split…** in a local's menu (or in the command
palette, on the local selected) opens its **split panel** in the evidence column's place;
selecting or clicking a local opens nothing. **Esc** or its **✕** closes it. Everything in it is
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

Give each definition or range a **name** and a **type**. Definitions given one name are one
variable; ranges given names are the boundaries you approve. **Apply the split** writes all of it,
for reading only, in one edit, which one Undo takes back, and closes the panel.

How the C follows:

- a definition decomp keeps in a register is split by decomp itself: it gets its own declaration
  and is used under its name from that value on. Definitions sharing a name are declared once;
- a definition decomp keeps in no register (a global's value it copied) and every range of a stack
  slot are shown by their names **by the display only**: decomp still keeps one variable there.
  The C renames the tokens of each range's instructions and declares each range's variable under
  the slot's, `size_t mib_len; /* asStack_48 from … to …: display only */`; the token's menu says
  it is display only. Every line keeps its instructions.

**Split here** on a value opens the split panel at the definition it prints, its name field
ready. On a stack slot whose address is taken it is refused, under the token, and says why: its
ranges are named in the split panel, or a union type serves it.

## What the compiler inserted

![sceTinyCanary: the stack protector folded into one line](img/canary-folded.png)

Code the compiler inserted, and that nobody wrote, is folded into one line. For example, a stack
protector's canary: `▸ /* stack protector: canary at rbp-0x10 (compiler) */`. The calls and the
return around it are kept. Click the line to show what it hides, and click again to fold it.

![View > Show compiler-inserted code: every fold open](img/canary-compiler.png)

**View > Show compiler-inserted code** opens every fold at once. Choose it again to fold them all.
The canary's local is labelled `canary (compiler)` in Rename or retype.

## How constants and globals read

The C says what a value means where the data can tell:

- A constant passed to a parameter whose type is a character (a `char`, or the `int` of a character
  function such as `strchr` or `memchr`) is shown as a character literal: `strchr(p,'.')`, not
  `strchr(p,0x2e)`.
- A constant passed to a parameter a family of names applies to ([Constants](constants.md)) is
  shown by the family's names: `open(path,O_RDWR)`, not `open(path,2)`. Flags are OR'd by their names, and a
  value no name covers stays a number.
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
