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

Start with [Installing](installing.md): requirements, building from source, the cache
and working without a store.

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
- **the evidence**: what the current step rests on ([Evidence](evidence.md)). FreeBSD's page opens
  in its place.

![The family panel of a type of its own floating over Both: the C and the assembly side by side under it](img/floating-both.png)

A **panel that edits** (Rename or retype, Name it, Split, Name this function, a source panel, a
family, a type of its own, a field's panel) opens in a window of its own that floats over the
columns, at first where the evidence is, wide enough for a form. It is never modal: the code, the
assembly, **Both**, **Call sites** and the steps stay usable under it, so you can choose another
view, follow a call or select a line and cite it while the panel is open, and what you typed in it
stays. Drag it by its
head to move it, and its right edge, its bottom edge or its corner to resize it: what it holds is
laid out at its width and wraps there, and a panel longer than the window scrolls in it. It opens
where you left it, at the size you left it, until you quit. Its head says what it is (*Edit*,
*Source*, *Family*, *Type*), and **×** closes it as **Cancel** and **Esc** do. One panel is open at
a time.

![The same panel over the call sites, what was typed in it kept](img/floating-sites.png)

![The function queue opened by its round button: the evidence is not drawn while it is open](img/functions-queue.png)

The columns are fixed: nothing is dragged, and nothing of the layout is saved. Project has no queue:
its sets and libraries are its material, what orbsdk gets and its setup its result. Header lists
what its file declares in the queue, the whole file in the material and the declaration selected in
the result; Review lists the pull request and what it changes, what a change does to the result, and
the verdict with the checks. Structures, Constants and Module state put their list in the queue, the
subject in the material and its steps in the result. The palette (⌘K) shows any view in its
workspace and column.

The window also reopens each project where you left it: the same library and function, the C or
the assembly, the list's view and set, the steps' selected step and the way **Back to where you
came from** goes.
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

What a command that is no edit did (a copy, a library opening) is said in a neutral strip where the
confirmation strip is; there is no status bar. What opening the project noticed (measurements made
by another orbatlas, a library of the store not measured) is a strip too, *Opening the project
noticed: …*, with **Open Project**, whose card offers what sets it right ([Jobs](jobs.md)).

The context line opens what you are looking at: the **firmware**, and another to **compare with**,
for the selected function's library ([Another firmware](project.md#another-firmware)); and, where the project
holds PS4 and PS5, the **platform** every view shows; the **SDK** level (every SDK, or one) is at
the top of [Project](project.md). They are what you look at, never the project's settings.

## The palette, the keys and the shortcut sheet

Everything can be done with the mouse. There is no menu bar: **Save** is in the top bar, every name
in the code has its own menu on a right click ([The code](code.md)), the project's commands are in
[Project](project.md), and every command is found in the palette. The top bar's
**⌘K: anything else** opens it.

![The palette with nothing typed: the step's own button, Skip this step, Undo and Save under Here, then Show and Go to](img/palette.png)

With nothing typed, the palette shows what can be done right here: under **Here** (the function
and the step shown, as `Here: sceTinyTakesPath, step "description"`) the step card's own button,
**Skip this step**, **Undo the last edit** and **Save**; under **Show**, **The assembly next to the
C**, **The manual page**, **FreeBSD's page for this function**, **The compiler's folded code** and
**The list on the left**; under **Go to**, **The next function in your queue** (in a set, it may be
in another library, which it opens as a click on its row does), **Functions with a note**
([Your note](steps.md#your-note)), then Structures ·
Constants · Module state · Project, then The whole header · Review a pull request….

![The palette with "Takes" typed: the functions found with where each stands, the FreeBSD pages matched for them, and the commands](img/palette-found.png)

Typing finds three things in one box: the functions of the queue's scope whose name or NID holds
what is typed, each with where it stands and what is left of it; the FreeBSD pages matched for
them; and the commands whose title holds it, each with its key where it has one. A section that
finds nothing says so (`none match "…"`). The arrows move the row, **Enter** runs it or opens the
function, **⌘Enter** opens a function without leaving your step (it is read as a call followed is,
[The code](code.md)), **Esc** closes the palette.

An address typed, `fn_ba0` or `0xba0`, is looked up in the library you are looking at, on the
platform shown: under **At this address** the palette offers *Open fn_ba0 in libSceTiny*,
the function of the library's image the address lies in, and says where it starts (an address
inside a function offers that function: *0xba4 is inside it; it starts at 0xba0*). **Enter**
reads it as a call followed is ([Follow and Back](code.md#follow-and-back)): your step does not
move. An address that lies in no function of the image says so in its row and opens nothing.

The keys are the platform's standard ones:

| key | what it does |
|---|---|
| Enter | accept the proposal, or open the menu of the name selected |
| F2 | name the thing under the cursor (**Name…**) |
| ⌘K | find or do anything |
| ⌘F | find in the code |
| ⌘Z, ⇧⌘Z | undo the last edit, redo |
| ⌘S | save |
| ⌘Q | quit |
| ⌘C, ⌘A | copy, select everything (in the C) |
| ⌘L | show or hide the list on the left |
| ⌘[ or Alt+← | back to where you came from |
| arrows | move through the code, name by name |
| Esc | close a menu, a card or a panel without applying it |
| ? | the shortcut sheet |

![The shortcut sheet: the keys and what each does, and where each old menu went](img/shortcuts.png)

**?**, typed where no field takes text, shows the shortcut sheet: the keys as your key map has
them, and, under *Looking for a menu?*, where each menu went: File's Save is in the top bar and
opening and creating projects in Project; Undo sits next to every change and in the unsaved list;
the workspaces are the top bar and the rest of View is the palette's Show; Go is the palette's Go
to; a token's commands are its menu in the code, or F2; Store and Library are in Project. Esc or a
click elsewhere closes it.

The key map is data. To change it, write `~/.config/orbatlas/keys.ron` (or name another file with
`$ORBATLAS_KEYS`) in the form of `crates/atlas-ui/assets/keys.ron`. Every key needs a modifier, or
must be a named key such as Enter, Escape or an arrow, so a letter typed into a field never runs a
command.
