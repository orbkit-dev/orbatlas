# The project

**Project**, in the top bar (also **View > Project**), shows what is open and what else you can
open. It lists nothing in a queue: its one view spans the window.

![Project: the project, its store, its libraries and its sets](img/project.png)

From top to bottom:

- **What you are looking at.** The **platform** and the **SDK** level (every SDK, or one) shown
  for the selected function's library: the viewer's, never the project's settings. The firmware
  and another to compare with are picked from the top bar's context line.
- **What there is to open.** The open project's name, a field to open another project by its
  directory (**Open**), and one to make a new project in a directory (**Create**). Creating a
  project writes an `orbatlas.toml` and the usual data directories, and keeps whatever is already
  in the directory. The projects you opened recently are listed here too, each with its own Open
  button. Leaving the current project asks about unsaved edits first.
- **Store.** Where the store is, and what it holds: one line per firmware and per corpus, with
  their file counts and sizes. **Point at the store** takes another directory. The
  **project firmware** picker chooses the firmware this project measures at.
- **Libraries.** Every library the project measures. For each one, the table shows its names file
  (or *no names file yet*), how many entries were measured and the mean progress of its functions,
  and an **Open** button. Open makes the library current: the Functions list switches to it and its
  first function is selected. Opening is not an edit and changes nothing on disk.
  A library the store exports but the project has not measured yet shows *not measured* and a
  **Measure** button in place of Open ([Jobs](jobs.md)).
- **Sets.** The constant sets the project names ([Constants](constants.md)). When you pick one
  here, the Functions list shows only the functions that set names.

## The progress, computed live

Each library's progress is computed from the session in memory, with your unsaved edits included,
by the same code that writes the site's numbers. Nothing is read from generated headers on disk. After
an edit, only the edited library is computed again, on a thread of its own. While it computes, its
row is dimmed and shows its old progress beside *computing…*. The window stays responsive the whole
time.

## A set as a filter

![The set tiny picked: the Functions list shows the two functions it names](img/functions-set.png)

Picking the set **tiny** narrows the Functions list on the left to its functions. The list's header
says `set tiny · 2 here`, and **clear the set** there shows every function again. The list's own
**set** picker does the same.
