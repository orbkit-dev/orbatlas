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
2. [The project](project.md): what is open, the store, the libraries and their progress, the sets.
3. [The functions list](functions.md): one library's functions, grouped by how far each is.
4. [The steps](steps.md): what is left to decide for a function, Take and Fill in.
5. [The code](code.md): the C and the assembly, the token menu, the cards, Follow and Back, the
   folds, the summary card.
6. [The evidence](evidence.md): what a step, a token or a prototype rests on.
7. [The manual and FreeBSD's page](manual.md).
8. [The header and the live preview](header.md).
9. [Structures and module state](structures.md): the API structures, this image's structures, and
   the module's own data.
10. [Constants](constants.md): the values callers pass, and the families of names that name them.
11. [Globals](globals.md): Name…, and the names proposed from the code.
12. [Jobs](jobs.md): adding to the store, measuring a library, regenerating measured/.
13. [Saving and quitting](saving.md).
14. [What is generated](generated.md): the headers, the manual pages and the site.
15. [Reviewing a pull request](review.md): what a pull request of the data changes, checked here.

## The window

![The window in its default layout, sceTinyTakesPath selected](img/window.png)

The window is a set of dockable tabs. The default layout puts these tabs on screen:

- **left**: Functions, with Module state behind it;
- **centre**: the C, with Project, Structures and Constants behind it;
- **right, top**: Manual, with Steps and FreeBSD's page behind it;
- **right, bottom**: Evidence.

Drag a tab by its title to move it, or drag a separator to resize two columns. The window keeps
your arrangement for the next run. **View > Reset the layout** brings the default back. The
Header and Review tabs are not in the default layout. **View > Header** and **View > Review** open
them beside the C.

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

The bar at the bottom shows what a command that is no edit did (a copy, a library opening). At its
right are the version pickers for the selected function's library: **platform**, **firmware**, **SDK** (every SDK, or one) and **compare**
(another firmware to compare with).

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
| ⌘[ | Go > Back |
| arrows | Go > the previous or next token, the line above or below |
| Enter | Go > Open the token's menu |
| F2 | Token > Rename… (an internal function, [The code](code.md#an-internal-function)) |
| Esc | closes a menu, a card or a dialog |

![The command palette, finding the commands that hold "the"](img/palette.png)

**⌘K** opens the command palette. Type part of a command's title, move with the arrows and press
Enter. The palette lists every command with its key, if it has one, and greys out the commands that
cannot run now.

The key map is data. To change it, write `~/.config/orbatlas/keys.ron` (or name another file with
`$ORBATLAS_KEYS`) in the form of `crates/atlas-ui/assets/keys.ron`. Every key needs a modifier, or
must be a named key such as Enter, Escape or an arrow, so a letter typed into a field never runs a
command.
