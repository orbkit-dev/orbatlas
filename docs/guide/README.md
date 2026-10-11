# orbatlas: the user's guide

orbatlas measures a platform's API from its own binaries, shows you what the measurement says
beside every field, lets you name what a measurement cannot give, and generates the headers, the
manual pages and the site from those names. This guide takes you through it step by step, one
panel at a time.

Every screenshot here is drawn by the tests (`cargo xtask screenshots`, see
[Getting started](getting-started.md#the-tests)) over **tiny**, the synthetic project the tests
build from a few lines of C. Its library is `libSceTiny`, and its functions are `sceTinyTakesPath`,
`sceTinyPassesSecond` and others like them. Nothing in a screenshot comes from a console's
binaries. Your own project looks the same, with your libraries in it.

## The pages

1. [Getting started](getting-started.md): what to install, the configuration file, opening a
   project, the store, and the tests.
2. [The project](project.md): where you left off, the sets and the libraries and how far each is,
   what orbsdk gets, what you are looking at, where the files are, and its dialogs.
3. [The functions list](functions.md): one library's functions, grouped by how far each is.
4. [The steps](steps.md): what is left to decide for a function, Take and Fill in.
5. [The code](code.md): the C and the assembly, what the step bears on, Find, the token menu, the
   cards, Follow and Back, the panels that name, the folds.
6. [The evidence](evidence.md): what a step, a token or a prototype rests on.
7. [The manual and FreeBSD's page](manual.md).
8. [The header and the live preview](header.md).
9. [Structures and module state](structures.md): the API structures in Structures; this image's
   structures, its named globals and the ranges its code touches in Module state.
10. [Constants](constants.md): the values callers pass, and the families of names that name them.
11. [Globals](globals.md): Name…, and the names proposed from the code.
12. [Jobs](jobs.md): adding to the store, measuring a library, regenerating measured/, each in
   the row it belongs to.
13. [Saving and quitting](saving.md).
14. [What is generated](generated.md): the headers, the manual pages and the site.
15. [Reviewing a pull request](review.md): what a pull request of the data changes, checked here.

## The window

![Functions, sceTinyTakesPath worked on: the queue folded to its rail, its manual page for the description step, the result and the next step, the evidence](img/window.png)

The window has one top bar and, under it, fixed columns. The bar holds **orbatlas**, the
**workspaces** (Functions, Structures, Constants, Module state, Project, then Header and Review),
the **context line** (what you are looking at: the library, the platform and the firmware, as
`libSceTiny · PS4 11.00`), how many edits are unsaved, **Save**, and the palette's key.

Every working workspace has the same columns, left to right:

- **the queue**: what is left to do, in groups ([The functions queue](functions.md)): the conflicts
  first, your move, later, ready, not yours, each row saying what is left of it. While you work on a function
  it is folded to a narrow **rail**, which says what is listed and how many are your move. Its
  round button, or **⌘L** (Ctrl+L elsewhere), opens it; it opens by itself once the function is
  ready. While it is open the evidence column is not drawn: the two never show together.
- **the material**: what you read. In Functions it follows the step: the manual page for the
  description, the errors and see also, the code (the C, the assembly, or both side by side) for
  the others. Its head chooses another for the step shown ([The manual and FreeBSD's
  page](manual.md), [The code](code.md)).
- **the result**: what orbsdk gets, the confirmation strip, the next step and all the steps
  ([Steps](steps.md)).
- **the evidence**: what the current step rests on ([Evidence](evidence.md)). A panel that edits
  (Rename or retype, Name it, Split, Name this function) opens in its place, never over the page,
  and so does FreeBSD's page.

![The function queue opened by its round button: the evidence is not drawn while it is open](img/functions-queue.png)

The columns are fixed: nothing is dragged, and nothing of the layout is saved. Project has no queue:
its sets and libraries are its material, what orbsdk gets and its setup its result. Header lists
what its file declares in the queue, the whole file in the material and the declaration selected in
the result; Review lists the pull request and what it changes, what a change does to the result, and
the verdict with the checks. Structures, Constants and Module state put their list in the queue, the
subject in the material and its steps in the result. The **View**
menu shows any view in its workspace and column.

The window also reopens each project where you left it: the same library and function, the C or
the assembly, the list's view and set, the steps' selected step and the way **Go > Back** goes.
[Saving and quitting](saving.md#what-the-window-remembers) says how.

**One selection is shared by every view.** When you choose a function in the Functions list, a
token in the C, a step, a structure or a set, it becomes the current subject. Every view then shows
its own side of that subject: the C shows the function's code, Steps shows what is left to decide
for it, Evidence shows what it rests on, and Manual shows its page.

**What an edit did is said where you made it.** A strip above the view says what just changed,
with **Undo** ([Saving](saving.md#what-just-changed-and-undo)); a refused edit is said next to the
control that asked it, and changes nothing. The words are plain: what goes to the header and what
is for reading only, the argument count, argument 1 and 2 counted from 1, your move and later; the
precise term, where it matters, is on the hover.

The bar at the bottom shows what a command that is no edit did (a copy, a library opening). The
context line opens **What you are looking at**: the **firmware** and another to **compare with**,
for the selected function's library; the **platform** and the **SDK** level (every SDK, or one) are
at the top of [Project](project.md). They are what you look at, never the project's settings.

## Menus, keys and the command palette

Everything can be done with the mouse. The menu bar holds every command: **File**, **Edit**,
**View**, **Go**, **Token**, **Store** and **Library**. Every token in the C also has its own menu,
on a right click. The keys are the platform's standard ones:

| key | command |
|---|---|
| ⌘S | File > Save |
| ⌘Q | File > Quit |
| ⌘Z, ⇧⌘Z | Edit > Undo, Redo |
| ⌘C, ⌘A | Edit > Copy, Select all (in the C) |
| ⌘F | Edit > Find… (in the C) |
| ⌘K | View > Command palette… |
| ⌘L | View > Show or hide the queue |
| ⌘[ | Go > Back |
| arrows | Go > the previous or next token, the line above or below |
| Enter | Go > Open the token's menu |
| F2 | Token > Rename… (an internal function, [The code](code.md#an-internal-function)) |
| Esc | closes a menu, a card, a panel that edits or a dialog |

![The command palette, finding the commands that hold "the"](img/palette.png)

**⌘K** opens the command palette. Type part of a command's title, move with the arrows and press
Enter. The palette lists every command with its key, if it has one, and greys out the commands that
cannot run now.

The key map is data. To change it, write `~/.config/orbatlas/keys.ron` (or name another file with
`$ORBATLAS_KEYS`) in the form of `crates/atlas-ui/assets/keys.ron`. Every key needs a modifier, or
must be a named key such as Enter, Escape or an arrow, so a letter typed into a field never runs a
command.
