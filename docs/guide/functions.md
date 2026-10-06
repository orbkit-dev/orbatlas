# The functions list

The Functions tab, on the left, lists one library's functions. Click a row to select that function
for every other view.

![The functions list beside the C](img/window.png)

At the top:

- **library**: the library shown. Picking another library opens it, just as Open in the
  [Project](project.md) tab does.
- **view**: `all`, `sce` (the functions with a known `sce` name), `named`, `unnamed`,
  `contradiction` (the functions whose names entry the measurement contradicts), or `internal`
  (the functions the image does not export, below).
- **set**: the members of one constant set only, or `none` for every function.
- **a name or a NID**: a search box.

Under these is the library's progress in one line: `ready R / exhausted E / N · mean M%`. Then come
the functions, in groups:

| group | what it means |
|---|---|
| ready | marked ready, and consistent with the measurement |
| exhausted | only a person's choice is left, or nothing more is known: ready to be marked |
| in progress | some of what a person decides is done |
| untouched | none of what a person decides is done |
| contradicts | its names entry contradicts the measurement |
| linked | an export that a pinned FreeBSD page makes libc's, linked through the NID database (never in the naming queue) |
| system | an export only a system image has (in no naming queue, except a set's that names it) |

Each row shows the function's name, or its NID if it has no name yet, and its progress. A check
mark means the function is named in names/; a name drawn in red contradicts the measurement. A mark
in brackets shows where a FreeBSD page could give the whole prototype: `[F <page>]` when its
prototype can be copied as it is, `[F → <function>]` for a function that forwards to another, and
`[FreeBSD]` when a page agrees but cannot be copied whole. Click a group's title to fold it.

When a set is picked, from here or from the [Project](project.md) tab, the list shows only the set's
functions, and its header names the set:

![The list narrowed to the set tiny](img/functions-set.png)

The `internal` view lists the functions the image does not export, in two groups, `internal,
named` (named in annotations/) and `internal, unnamed`, each by its name or `fn_<address>`. In
place of a progress each row shows `← N`: how many direct calls and jumps of the image reach it.
Click a row to open its C, where it is named and typed ([An internal function](code.md#an-internal-function)).
A set narrows the view to nothing: a set's members are exports.
