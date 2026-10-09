# The functions list

The function list is Functions' queue, the left column. Click a row to select that function for
every other view; the list then folds to its rail while you work on it. Its round button, or **⌘L**,
opens it again, and it opens by itself once the function is ready.

![The function list open beside the C and the result](img/functions-queue.png)

At the top:

- **library**: the library shown. Picking another library opens it, just as Open in the
  [Project](project.md) does. The list stays open over the library's first function.
- **view**: `all`, `sce` (the functions with a known `sce` name), `named`, `no name yet`,
  `conflicts` (the functions whose names entry conflicts with the measurement), or `not exported`
  (the functions the image does not export, below).
- **set**: the functions one application needs, from the project's sets, or `none` for every
  function.
- **a name or a NID**: a search box.

Under these is the library's progress in one line: `ready R · your move E · later L of N · M% on
average`, and `not yours K` where libc or the system images declare some of it (the line in
`atlas-cli`'s own words is on its hover). Then come the functions, in groups; a group's hover says
what it means:

| group | what it means |
|---|---|
| ready | marked ready, and consistent with the measurement |
| your move | only your choice is left: every measurement that could settle more has run |
| later | begun, or not begun: a measurement or a choice is still to come |
| conflicts | its names entry conflicts with the measurement |
| not yours: libc declares it | an export that a pinned FreeBSD page makes libc's, linked through the NID database (never in the naming queue) |
| not yours: system processes only | an export only a system image has (in no naming queue, except a set's that names it) |

Each row shows the function's name, or `<NID> · no name yet` if nothing names it, and its
progress. A check mark means the function is named for the header; a name drawn in red conflicts
with the measurement. A mark
in brackets shows where a FreeBSD page could give the whole prototype: `[F <page>]` when its
prototype can be copied as it is, `[F → <function>]` for a function that forwards to another, and
`[FreeBSD]` when a page agrees but cannot be copied whole. Click a group's title to fold it.

When a set is picked, from here or from [Project](project.md), the list shows only the set's
functions, and its header names the set:

![The list narrowed to the set tiny](img/functions-set.png)

The `not exported` view lists the functions the image does not export, in two groups, `not
exported, named` (named for reading only) and `not exported, no name yet`, each by its name or
`fn_<address> · no name yet`. In
place of a progress each row shows `← N`: how many direct calls and jumps of the image reach it.
Click a row to open its C, where it is named and typed ([An internal function](code.md#an-internal-function)).
A set narrows the view to nothing: a set's members are exports.
