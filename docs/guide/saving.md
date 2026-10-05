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
