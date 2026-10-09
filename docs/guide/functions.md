# The functions queue

The function queue is Functions' left column: what is left to name, in groups. Click a row to
select that function for every other view; the queue then folds to its rail while you work on it.
The rail says what the queue lists and how many functions are your move in it: `libSceTiny · 2
your move`. Its round button, or **⌘L**, opens it again, and it opens by itself once the function is
ready.

![The function queue open beside the C and the result](img/functions-queue.png)

At the top:

- **Show the functions of**: the queue's scope, `set: <set>` or `library: <library>`. The set is
  the functions one application needs, from the project's sets; where there are several, the set
  button's menu picks one. With the library chosen, its button's menu opens another library, just
  as Open in the [Project](project.md) does; the queue stays open over the library's first
  function. Under the buttons the queue says what it lists: `68 exported functions of
  libSceTiny.`, or `2 functions of set tiny in libSceTiny.`; its hover is the library's tally,
  `your move 2 · later 64 · ready 0 · not yours 2`.
- **Find a function or NID**: a search box. A search that finds nothing says so.
- **view**: `all`, `sce` (the functions with a known `sce` name), `named`, `no name yet`,
  `conflicts`, or `not exported` (the functions the image does not export, below).

Then come the groups, always in this order:

| group | what it means |
|---|---|
| Conflicts | something you entered disagrees with a measurement; drawn only when there are any, and always first |
| Your move | only a decision of yours is missing: every measurement that could settle more has run |
| Later | needs a measurement first, or not opened yet |
| Ready | in the header, signed off by you |
| Not yours | libc declares it, or only system processes import it (never in the naming queue) |

Your move and Conflicts are open; Later, Ready and Not yours are folded under a line, each with
its count and what it means. Click a group's title to open or fold it. A group shows its first
rows, and `and N more` shows the rest; your move lists the function with the fewest steps left
first. The function worked on opens its group.

Each row shows the function's name, or `<NID> · no name yet` if nothing names it, and under it
what is left of it, in the words of its steps: `left: argument 2, description`, `left: your OK`
(only Ready is left), `left: a name, then everything` (nothing is named yet). What waits on a
measurement comes after the rest: `waits for a measurement: argument count`, tagged `needs a
console run` where only a console run can give it. A step written with no source is `a source for
<step>`. In Conflicts a row says what it conflicts with, in the check's words. The NID, and the
FreeBSD page that could give the whole prototype, are on the row's hover.

![A conflict, the queue's first group](img/functions-conflict.png)

When a set is picked, from here or from [Project](project.md), the queue shows only the set's
functions, and its scope says so:

![The queue narrowed to the set tiny](img/functions-set.png)

The `not exported` view lists the functions the image does not export, in two groups, `not
exported, named` (named for reading only) and `not exported, no name yet`, each by its name or
`fn_<address> · no name yet`. Each row says how many direct calls and jumps of the image reach
it: `called from N places`. Click a row to open its C, where it is named and typed ([An internal
function](code.md#an-internal-function)). A set narrows the view to nothing: a set's members are
exports.
