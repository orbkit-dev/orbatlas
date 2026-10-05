# Constants

The Constants tab, behind the C, lists the arguments that callers pass constants to, and the
constant **sets** that name those values. A set bound to an argument makes the C read the
constant by its name ([The code](code.md#how-constants-and-globals-read)), and makes the header
declare the argument with the set's type.

![clock_gettime's argument 0: what callers pass, and the FreeBSD family proposed](img/constants.png)

## The arguments

On the left, under **ARGUMENTS**, is one compact row per argument: the function and the argument's
position, its parameter, and a badge. The badge is the set bound to it (`clockid`), or the best
proposal (`CLOCK_*?`). Above the rows:

- **search**: a function, a type or a parameter's name;
- **all**, **no set**, **with a proposal**: which arguments to list.

Click a row to see the argument's details on the right:

- **what callers pass**: each value, how many call sites pass it, and its name if a set gives one;
- **FreeBSD families proposed**: the families of `#define`s in the pinned FreeBSD headers that the
  parameter's type or name points at, each with how many of the values it covers and its gaps
  (`gaps 19`), and **Make a set from it…**;
- **next**: what the argument needs, with **Bind to set…**.

No set is proposed for a parameter measured as used as a pointer, nor for one that callers only
ever pass 0.

## Bind to set…

**Bind to set…**, on a row, in the details, in the sets section (**A new set…**) or on an
argument's values row in [Steps](steps.md), opens one dialog:

![The new-set dialog for clock_gettime's argument 0, filled in from FreeBSD's CLOCK_ family](img/make-set.png)

- **Make a new set**, or **Bind** a set that exists (`clockid — names 3 of 4`);
- **the set's name** and its **kind**: `enum` (one value) or `flags` (values OR'd together);
- **Where do the values come from?** **A FreeBSD header** (pick a family: its tree, header and
  prefix) or **My own values**;
- the values the family gives, each with its name. A value callers pass that no name covers is
  marked as a gap (`19 is a gap`);
- **the binding cites** the source: the FreeBSD tree's commit, the file and the line;
- **bind it to**: the parameter's **type** (every parameter of that type), this **parameter** only,
  or **nothing yet**.

**Make and bind** is one edit. **Make** makes the set without binding it. **Cancel** changes
nothing. A set taken from a FreeBSD family is carried into external/freebsd-man/ when you save.

## The sets

Under **SETS** are the project's sets, grouped by what each is bound to: a type, a parameter or a
field, or nothing yet. Select one to see its values, each with its source, its gaps, and what it is
bound to. From there a set can be bound and unbound, its kind changed, or the set removed.
