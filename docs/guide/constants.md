# Constants

The Constants workspace holds the arguments that callers pass plain numbers to, and the
**families of names** that name those values. A family whose names apply to an argument makes the
C read the number by its name ([The code](code.md#how-constants-and-globals-read)), and the header
declare the argument with the family's type.

![clock_gettime's argument 1: what callers pass, and the FreeBSD family proposed](img/constants.png)

## The queue

The queue holds one row per argument, the function and the argument counted from 1
(`clock_gettime · argument 1`), in its groups (your move, ready), each saying what is left of it.
Under them are the **Families of names**, and **A new family…**. **Show the arguments of** is the
library; **Find an argument or a family** finds a function, a type, a parameter's name or a
family's.

## An argument

- In the material column is **what callers pass**: each value, how many call sites pass it, its
  name, and where the name comes from; the values the step names are outlined. Under it is how
  the values mix, where the names apply, and the rest of the family.
- In the result column is what **libSceTiny.h** writes for the argument: its declaration and, after
  the declarations as the header has them, its family's lines: the `#include` of the FreeBSD header
  its names come from, and each name of your own as a `#define` with its source. Then **in the
  code**, every call site as the C will read it. Under it is the **next step** and **All steps**:
  what the values are called, where the names apply (the type, every parameter of it, or this
  argument only), each value with no name, and ready.
- The evidence column holds what bears on the step: what callers pass, and each FreeBSD family
  that names these values, with how many of them it covers.

The values and their call sites are measured. You choose the names and where they apply.

**Use CLOCK_*** takes the family proposed, in one edit. **My own values…** opens the family panel.

### A value with no name

![sceTinyTakesMode's argument 1: 99 has no name](img/constants-value.png)

A value no name covers is a step of its own: type a name, and the card shows the `#define` the
header gets; **Call it …** makes it. **Leave it a number** is a valid answer: the value stays a
number, and the step is settled for you.

## The family panel

![A family from FreeBSD's headers, the header picked by you](img/constants-family.png)

The panel is drawn in the floating window over the columns (see [the screen](README.md)):

- **From a FreeBSD header**: the headers that define names for these values, each saying how
  many it covers, the families that exist already, **or another header** and its **prefix**, and
  each value with its name in that header (`19`: `no name in this header`). **Use this family**
  makes it, its first `#define` as the source; it waits while the family is read.
- **Names of my own**: each row a value, its name, **your note** (optional, yours and never a
  source) and **its source**, the evidence proposed under it (the line selected in the code; for
  a type of its own, the function's call sites), **+ another value**, **your note on it** for the
  family, and what the header gets. Each row is checked as you type and a refusal is said at its
  row and field; **Apply** waits until none stands, and makes the family, each value with its own
  source, in one edit (bound to the argument, with the source you give at the bottom).

How the values mix is **one at a time** or **flags that combine**. A family of names of your own
asks **its type (a fixed-width integer)** too: proposed from the width the argument is measured
at, else `int32_t` for one at a time and `uint32_t` for flags, until you type another. **A new family…** in the queue
opens the panel for no argument: a family named, its values yours. **A family of names for it…**
on an argument's values row in [Steps](steps.md) opens Constants with the panel open.
The same panel is a [type of its own](steps.md#a-type-of-its-own) made from a function's return
type step or an argument's, bound to it; Constants stays the view of every family, those made
there included.

A refusal is said under the field it is about, or under the button that asked it, and nothing
changes.

## A family is a type

A family is a type of its name (decision-24): the header declares `typedef int32_t clockid;`
before the prototypes and its names as `#define`s after them, so a caller's code can declare a
`clockid` and compare it with the names. A family whose name a FreeBSD header
declares (`clockid_t`) is that header's type and gets no typedef. A parameter, a field or a return
spelled with the family's name takes its names in the code with no binding of its own; the
[return type step](steps.md#a-return-type-of-a-family-of-names) offers the library's families as
types. The type's base is a fixed-width integer, always recorded with a family of your own, never
read from where its names apply; `atlas-cli check` asks for it where it is not
(`set-without-base`), and refuses an argument used at more bits than the base or a return of
another width (`binding-not-the-base`). A family is made with its type; **Change its type…** in a
family's card opens the panel in the floating window: **its type (a fixed-width integer)**, the
source, **Apply**, held to where its names apply, a refusal said under the field.

## A family

Select a family in the queue to see its values, each with its source (your notes on the family
and on the value shown on hover over it, as yours and never as a source), where its names apply
(**No longer** takes one away), how they mix, **Add a value of my own…** and **Remove the
family…**, which asks once, small, before it removes the family and every place its names apply
to.

## From the code

Right-click a number passed to a function ([The code](code.md#the-token-menu)): **Read it as …**
takes the family that names it, and **Give this value a name of your own…** opens Constants on
its argument, at its step where a family names the argument already, else in the panel with the
value in its first row.
