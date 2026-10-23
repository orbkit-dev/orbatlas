# The functions queue

The function queue is Functions' left column: what is left to name, in groups. Click a row to
select that function for every other view; the queue then folds to its rail while you work on it.
The rail says what the queue lists and how many functions are your move in it: `libSceTiny · 2
your move`. Its round button, or **⌘L**, opens it again, and it opens by itself once the function is
ready.

![The function queue open beside the C and the result](img/functions-queue.png)

At the top:

- **Show the functions of**: the queue's scope, `set: <set>` or `library: <library>`. The set is
  the functions one application needs, from the project's sets, in every library; where there are
  several, the set button's menu picks one. With the library chosen, its button's menu opens
  another library, just as Open in the [Project](project.md) does; the queue stays open over the
  library's first function. Under the buttons the queue says what it lists: `68 exported functions
  of libSceTiny.`, its hover the library's tally, `your move 2 · later 64 · ready 0 · not yours
  2`; or `3 functions of set tiny in 2 libraries.`, its hover each library's tally on a line of
  its own, `libSceTiny: your move 1 · later 1 · ready 0`. A function of the set that no library of
  the platform measures is counted after them, and named on the hover's last line: on PS5, where
  tiny measures nothing, `0 functions of set tiny, 3 not measured.`, its hover `not measured:
  sceTinyPassesSecond, sceTinyTakesPath, sceTinyCallerOne`.
- **Find a function or NID**: a search box. A search that finds nothing says so, with the close
  matches ([below](#when-the-queue-shows-nothing-to-do)).
- **view**, at the search box's right (`all ▾`): `all`, `sce` (the functions with a known `sce`
  name), `named`, `no name yet`, `conflicts`, or `not exported` (the functions the image does not
  export, below). A view other than `all` is drawn in teal, so a narrowed queue says so.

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
FreeBSD page that could give the whole prototype, are on the row's hover. A function with a note of
yours carries ¶ at the right of its name, the note's first line on its hover ([Your
note](steps.md#your-note)).

![A conflict, the queue's first group](img/functions-conflict.png)

When a set is picked, from here or from [Project](project.md), the queue shows the set's functions
from every library of the platform you are on, in the same groups, and its scope says so. Each row
names its library before what is left of it: `libSceTinyCaller · left: a name, then everything`.
The note counts the libraries (`in libSceTiny.` where one holds them all), and the search and the
view and platform filters apply to the whole set. Click a row of another library to open that
library at it, as Open in [Project](project.md) does; the queue keeps the set. The palette's **The
next function in your queue** opens another library the same way when the next one of your move is
there, and the status says the library opened. What you have not saved in the library you
leave is kept, as whenever you open another library, and saved with the rest:

![The queue narrowed to the set tiny](img/functions-set.png)

The `not exported` view lists the functions the image does not export, in two groups, `not
exported, named` (named for reading only) and `not exported, no name yet`, each by its name or
`fn_<address> · no name yet`. Each row says how many direct calls and jumps of the image reach
it: `called from N places`. Click a row to open its C, where it is named and typed ([An internal
function](code.md#an-internal-function)). A set narrows the view to nothing: a set's members are
exports.

## When the queue shows nothing to do

The queue never leaves you at a blank list: it says why and what to do next.

- **Nothing named yet.** In a library none of whose functions has a name, a card says *Nothing is
  named in libSceTinyCaller yet*, how many functions it measures, that the first step of each is
  its name, and **Start with** the one the tool knows most about.
- **Nothing is your move.** Where every function waits for later, the card *Your move 0* says
  *Nothing is waiting on you in* the set or the library, and how many are left for later; **See
  what each one needs** opens Later, and, in a set, **Work on all of** the library widens the scope.
- **A search that finds nothing** says *No function in libSceTiny matches "Tkaes".* and lists the
  **Close matches**, the names a letter or two away; in a set, **Search all of** the library
  searches the whole library.

![A search that finds nothing: No function in libSceTiny matches "Tkaes", and its close matches](img/no-match.png)

A function whose measurements cannot be read is said in the result column, beside the code:

![This function cannot be shown: its measurements are not in the project's files, your names are not affected, Measure the library again, and the tool's own message behind a link](img/cannot-show.png)

*This function cannot be shown* says what is missing, that your names are not affected and that the
library's other functions open as usual. **Measure the library again** measures it in its row in
[Project](project.md) ([Jobs](jobs.md)); **show the tool's own message** shows the precise words.
Anything else that did not load says *This did not load:* and why, where it would be drawn, with
the way on.

C++ functions keep their symbol in the queue, with the demangled spelling beside
it. Search also matches that readable spelling, ignoring case: `operator delete`
finds `_ZdlPv`. A name that cannot be demangled has no extra spelling.
