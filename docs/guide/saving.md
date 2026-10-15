# Saving and quitting

Every edit you make (a Take, a field filled in, a family of names applied, a global named) is
kept in the session
in memory until you save. Every view shows the session with your unsaved edits: the C, the steps,
the progress, the header, the manual and the preview. The top bar counts them (`all saved`,
`1 unsaved edit`, `3 unsaved edits`), and its **Save** saves (⌘S). On macOS, the window's close
button shows a dot while anything is unsaved.

## What just changed, and Undo

After each edit a green strip above the view you made it from says what just changed, in plain
words (`Named sceTinyPassesSecond`, `Argument 1 is named path`), with **Undo** beside it. Undo
takes back that edit, the last one; the strip then says what it took back (`Undone: …`). Edits are
undone one after another, the last first. A refused edit changes nothing: it is said next to the
control that asked it (under the field, the button, the checkbox or the token), with *Not applied:
nothing changed, nothing saved.*, and the strip still says the last edit that was made.

- **Save** (⌘S) writes every file that has edits: names/ (what goes to the header), the names for
  reading only, sets/, and external/freebsd-man/ for what the names pull from FreeBSD's pages. The
  strip names the files written, and offers no Undo: a save is not undone. A save writes every
  file whose check passes; a file it refuses keeps its edits, unsaved (below).
- **Undo the last edit** (⌘Z) and **Redo** (⇧⌘Z), in the palette, step through the edits since the
  last save, as the strip's Undo does. Each edit is one undo step, a Take included.

## The unsaved edits

![Not saved yet, under the top bar's 1 unsaved edit: the edit, its library and when, Undo, the file a save writes, Save all and Discard all…](img/unsaved.png)

The top bar's `1 unsaved edit` (or `3 unsaved edits`) is a link: it opens **Not saved yet** under
it (as does **The unsaved edits** in the palette). Each edit says what it did, its library and when
(`libSceTiny · just now`), the last first. **Undo** is on the last one: edits are taken back the
last first. Under them it says which files a save writes (`Saving writes 1 file:
names/libSceTiny.yaml.`), then **Save all** (⌘S) and **Discard all…**. Esc or a click elsewhere
closes it.

![Discard 1 unsaved edit?: the edits that go, Discard 1 edit and Keep them](img/discard.png)

**Discard all…** (and **Discard all unsaved edits…** in the palette) is the one place that asks
twice: *Discard 1 unsaved edit?* says the files on disk stay as they are and lists the edits that
are gone for good. **Discard 1 edit** puts the session back as it was on disk; **Keep them**, Enter
and Esc all keep the edits.

## A save that cannot take everything

A save writes every file whose check passes, and names each file it refuses, under **Save**
where it was pressed: how many edits were written (*1 of 2 edits saved*), each edit marked written
(✓) or not (✗), and why the file was not written: what in it contradicts the measurement
(*names/libSceTiny.yaml was not written: …*). One refused file never holds the others back. The edits of the file refused
stay in the unsaved list, in their order; the others are written and gone from it.

- **Go to it** (Enter) opens the step its contradiction is fixed at.
- **Undo that edit** takes back the edit the file was refused for, where it is the last one. Undo
  takes edits back the last first, and never in another order: where that edit is not the last,
  the card says what Undo takes back first, and offers **Undo the last edit**.
- Esc puts it away.

### A function not finished yet

A file is written only once its check passes, and a function's entry needs its steps done: a
name alone, with no return type yet, is not an entry the header can be made from. That is work
not finished, not a mistake, and it is said so, in plain ink, from the moment the function is
named.

![The result panel, after naming sceTinyPassesSecond: it is not finished, its return type is the next step, with Go to its return type](img/not-finished-result.png)

Under the result: *sceTinyPassesSecond is not finished: its return type is the next step.
libSceTiny.h is written once the function's steps are done; what you entered is kept.* **Go to its
return type** opens that step.

![0 of 1 edit saved: sceTinyPassesSecond is not finished, your edit is kept, unsaved, with Go to its return type and Undo that edit](img/not-finished.png)

A save pressed then writes every other file and keeps that one's edits, unsaved:
*sceTinyPassesSecond is not finished: its return type is the next step. Your edit is kept, unsaved;
names/libSceTiny.yaml is written once the function's steps are done.* **Go to its return type**
(Enter) opens the step; **Undo that edit** takes the name back. Once the step is done, Save writes
the file.

A part not given yet is a step not done: the return type, an argument's type. Anything else check
refuses contradicts what is measured, and is said as above, with why (and, under the result, *Not
written now:* and the check's words).

### Changed on disk, or not saved at all

A file that changed on disk since it was read (another program wrote it, or a checkout) is not
written over unasked: it is named the same way, and its edits stay. **Write mine over it** saves
again, writing your version over that file alone; Esc leaves the other version on disk. A save that could not be asked at all is said under Save as *Not saved*, why, and
*Your edits are still here, unsaved, waiting for you.*; **Keep editing**, or Esc, puts it away.

## What you saved, and committing it

A save writes files; it commits nothing. **Review what I changed** (in Review, in
[Project](project.md) and in the palette) shows what your saved files change from the project's
`HEAD`, checked as a pull request is, and commits them as you, with a message made of what you
named: [review.md](review.md#reviewing-what-you-changed-and-committing-it). Unsaved edits are not
in it, and it says how many there are: save first.

## Leaving with unsaved edits

Leaving a project with unsaved edits asks first. That happens when you use the window's close
button, ⌘Q, the palette's **Quit**, or open another project.

![1 edit is not saved, in libSceTiny: show them, Save and quit, Quit without saving, Stay](img/quit.png)

The card says how many edits are not saved, and in which libraries (*In libSceTiny.*); **show
them** lists what each did.

- **Save and quit** saves, then goes on. Enter is this one. When the save leaves edits unsaved, the
  card stays and lists them; when it is refused, the card says why, and that nothing was saved.
- **Quit without saving** goes on and saves nothing.
- **Stay**, or Esc, stays, and keeps the edits.

For another project the buttons are **Save and open**, **Open without saving** and **Stay**. With
nothing unsaved, the window closes, or the other project opens, at once.

## What the window remembers

When the window closes, it keeps a few things for the next run. They belong to you, the viewer,
and are never written into the project:

- the steps you skipped for now;
- the projects you opened recently;
- for each project, by its directory, where you left it: the function shown (and so its library),
  the C or the assembly, the functions list's view and set, the selected step, and the last few
  places **Back to where you came from** returns to.

Opening the project again shows that place, an unexported function's too, whatever the set the
list is narrowed to. If its function is no longer in its library, the window opens that library at
its first function; if the library is no longer in the project, the window opens where it would
with nothing remembered. Either way it says nothing about it. A library named
on the command line (`orbatlas --library <name>`) wins: the remembered place is used only when it
is in that library. Choosing a function or opening a library before the place has loaded wins too.
