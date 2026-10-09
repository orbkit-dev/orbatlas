# Saving and quitting

Every edit you make (a Take, a field filled in, a family of names applied, a global named) is
kept in the session
in memory until you save. Every view shows the session with your unsaved edits: the C, the steps,
the progress, the header, the manual and the preview. The top bar counts them (`all saved`,
`1 unsaved edit`, `3 unsaved edits`), and its **Save** saves, as **File > Save** (⌘S) does. On macOS,
the window's close button shows a dot while anything is unsaved.

## What just changed, and Undo

After each edit a green strip above the view you made it from says what just changed, in plain
words (`Named sceTinyPassesSecond`, `Argument 1 is named path`), with **Undo** beside it. Undo
takes back that edit, the last one; the strip then says what it took back (`Undone: …`). Edits are
undone one after another, the last first. A refused edit changes nothing: it is said next to the
control that asked it (under the field, the button, the checkbox or the token), with *Not applied:
nothing changed, nothing saved.*, and the strip still says the last edit that was made. The bottom
bar is never where a refusal is said.

- **File > Save** (⌘S) writes every file that has edits: names/ (what goes to the header),
  annotations/ (what is for reading only), sets/, and external/freebsd-man/ for what the names now
  pull from FreeBSD's pages. The strip names the files written, and offers no Undo: a save is not
  undone. A file that changed on disk since it was read is not overwritten: the save is refused,
  where the strip is, and the refusal names the file.
- **Edit > Undo** (⌘Z) and **Edit > Redo** (⇧⌘Z) step through the edits since the last save, as the
  strip's Undo does. Each edit is one undo step, a Take included.
- **File > Discard unsaved edits** puts the session back as it was on disk.

## Leaving with unsaved edits

Leaving a project with unsaved edits asks first. That happens when you use the window's close
button, ⌘Q, **File > Quit**, or open another project.

![The question on File > Quit after one Take: 1 unsaved edit in 1 library](img/quit.png)

The dialog says how many edits are unsaved, in which libraries, and how many edits each library
has.

- **Save** saves, then goes on. Enter is Save. When the save is refused, the dialog stays open and
  says why, under its question, and that nothing was saved.
- **Don't Save** goes on and saves nothing.
- **Cancel**, or Esc, stays, and keeps the edits.

With nothing unsaved, the window closes, or the other project opens, at once.

## What the window remembers

When the window closes, it keeps a few things for the next run. They belong to you, the viewer,
and are never written into the project:

- the steps you skipped for now;
- the projects you opened recently;
- for each project, by its directory, where you left it: the function shown (and so its library),
  the C or the assembly, the functions list's view and set, the selected step, and the last few
  places **Go > Back** returns to.

Opening the project again shows that place, an unexported function's too, whatever the set the
list is narrowed to. If its function is no longer in its library, the window opens that library at
its first function; if the library is no longer in the project, the window opens where it would
with nothing remembered. Either way it says nothing about it. A library named
on the command line (`orbatlas --library <name>`) wins: the remembered place is used only when it
is in that library. Choosing a function or opening a library before the place has loaded wins too.
