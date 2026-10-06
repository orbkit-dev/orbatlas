# Saving and quitting

Every edit you make (a Take, a field filled in, a set bound, a global named) is kept in the session
in memory until you save. Every view shows the session with your unsaved edits: the C, the steps,
the progress, the header, the manual and the preview. On macOS, the window's close button shows a
dot while anything is unsaved.

- **File > Save** (⌘S) writes every file that has edits: names/, annotations/, sets/, and
  external/freebsd-man/ for what the names now carry from FreeBSD's pages. The bottom bar names the
  files written. A file that changed on disk since it was read is not overwritten: the save refuses
  it and names the file.
- **Edit > Undo** (⌘Z) and **Edit > Redo** (⇧⌘Z) step through the edits since the last save. Each
  edit is one undo step, a Take included.
- **File > Discard unsaved edits** puts the session back as it was on disk.

## Leaving with unsaved edits

Leaving a project with unsaved edits asks first. That happens when you use the window's close
button, ⌘Q, **File > Quit**, or open another project.

![The question on File > Quit after one Take: 1 unsaved edit in 1 library](img/quit.png)

The dialog says how many edits are unsaved, in which libraries, and how many edits each library
has.

- **Save** saves, then goes on. Enter is Save. When the save is refused, the window stays open and
  says why.
- **Don't Save** goes on and saves nothing.
- **Cancel**, or Esc, stays, and keeps the edits.

With nothing unsaved, the window closes, or the other project opens, at once.

## What the window remembers

When the window closes, it keeps a few things for the next run. They belong to you, the viewer,
and are never written into the project:

- the layout of the tabs;
- the projects you opened recently;
- for each project, by its directory, where you left it: the function shown (and so its library),
  the C or the listing, the functions list's view and set, the selected step, and the last few
  places **Go > Back** returns to.

Opening the project again shows that place, an unexported function's too, whatever the set the
list is narrowed to. If its function is no longer in its library, the window opens that library at
its first function; if the library is no longer in the project, the window opens where it would
with nothing remembered. Either way it says nothing about it. A library named
on the command line (`orbatlas --library <name>`) wins: the remembered place is used only when it
is in that library. Choosing a function or opening a library before the place has loaded wins too.
