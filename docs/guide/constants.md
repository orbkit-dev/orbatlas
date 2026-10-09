# Constants

The Constants workspace lists, in its queue column, the arguments that callers pass constants to, and the
**families of names** that name those values (a set of constants, as the data calls it). A family
whose names apply to an argument makes the C read the constant by its name
([The code](code.md#how-constants-and-globals-read)), and makes the header declare the argument
with the family's type.

![clock_gettime's argument 1: what callers pass, and the FreeBSD family proposed](img/constants.png)

## The arguments

The queue holds one row per argument: the function and the argument (counted from 1:
`clock_gettime · argument 1`), and under it where its names come from: `names come from clockid`,
or the best proposal, `names could come from CLOCK_* · 2 values passed`. The parameter is on the
row's hover. The arguments no family's names apply to are **Your move**; those a family's names
apply to are **Ready**. Above them:

- **Show the arguments of**: the library (a set is not offered yet);
- **Find an argument or a family**: a function, a type, a parameter's name or a family's.

Click a row to see the argument's details on the right:

- **what callers pass**: each value, how many call sites pass it, and its name if a family gives
  one;
- **FreeBSD families proposed**: the families of `#define`s in the pinned FreeBSD headers that the
  parameter's type or name points at, each with how many of the values it covers and those it has
  no name for (`no name for 19`), and **A new family from it…**;
- **next**: what the argument needs, with **Apply a family of names…**.

No family is proposed for a parameter measured as used as a pointer, nor for one that callers only
ever pass 0.

## Apply a family of names…

**Apply a family of names…** under the queue for the argument selected, or in the details, **A new
family of names…** under the families, and **A family of names for it…** on an argument's values row in
[Steps](steps.md) open one dialog:

![The new family's dialog for clock_gettime's argument 1, filled in from FreeBSD's CLOCK_ family](img/make-set.png)

- **Make a new family**, or **Apply** one that exists (`clockid — names 3 of 4`);
- **the family's name** and its **kind**: `enum` (one value) or `flags` (values OR'd together);
- **Where do the values come from?** **A FreeBSD header** (pick a family: its tree, header and
  prefix) or **My own values**;
- the values the family gives, each with its name. A value callers pass that no name covers is
  marked (`19 has no name`);
- **where its names apply cites** the source: the FreeBSD tree's commit, the file and the line;
- **its names apply to**: the parameter's **type** (every parameter of that type), this
  **parameter** only, or **nothing yet**.

**Make, its names applying to …** is one edit. **Make** makes the family without applying it.
**Cancel** changes nothing. A family taken from FreeBSD is pulled into external/freebsd-man/ when
you save. A refusal is said under the field it is about, or under the button that asked it, and
nothing changes.

## The families of names

Under **Families of names** are the project's families, each saying where its names come from and
what they apply to: a type, a parameter or a field, or nothing yet. Select one to see its values, each with its source,
the values with no name, and what its names apply to. From there it can be applied and taken off,
its kind changed, or the family removed.
