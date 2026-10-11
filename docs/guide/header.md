# The header and the live preview

## Header

**Header**, in the top bar (also **The whole header** in the palette), opens the Header workspace: the header is the
product, as `atlas-cli generate` would write it now, your unsaved edits included. Nothing is
written to disk.

![libSceTiny's header as generated now: what it declares, the whole file, the declaration selected](img/header.png)

- **The queue: what is in this file.** First whether it builds: the header is compiled on its own
  by the pinned clang for the console's target, and its size and offset checks (its
  `_Static_assert`s) hold or do not. Then its **structures** and its **functions**, each saying
  whether its line is **complete** (it says everything you entered) or **partial** (it says less),
  and why in a few words: `not marked ready`, `argument list left out`, `2 regions are filler`.
  **Show only** narrows the list to the partial ones or those not ready yet, and **every** lists
  them all again. A function with no name yet is not declared in the file.
- **The material: the whole file.** A choice of the files (`libSceTiny.h`, `libSceTiny.names.h`)
  and **Copy the file**. The file is drawn as it is written, but what repeats itself is folded into
  one line that says how many lines it folds, all of them in the file: the provenance block at the
  top (every declaration carries a link to its evidence, [What is generated](generated.md)), the
  `_Static_assert`s, each declaration's C++ spelling (`f(...)`, under its C line), the pragmas that
  switch a compiler warning off for a section. The declaration selected is marked, and on its line
  stands `complete` or `partial`. Click a line to select the declaration it is in.
- **The result: this declaration.** What the header says against what you entered, whether they
  match, why the line says less where it does, and the one way on: **Go to its next step** (it
  names the step, and **Enter** does it), or **Open in Structures** for a structure. Under it, the
  evidence: what each part of the line rests on, measured, FreeBSD's or yours.

![A partial declaration: its argument list is left out until the argument count is settled](img/header-partial.png)

When the generator refuses (a name that conflicts with the measurement, for example), the refusal
is shown in place of the file, and nothing is declared.

## Preview in browser

**Preview in browser**, in [Project](project.md) (also in the palette), shows the
site the way `atlas-cli site` would write it now, unsaved edits included, and opens the selected
function's page in your browser. The first time you choose it, a small server starts in the
orbatlas binary:

- it listens on `127.0.0.1` only, on a port the system picks, which the bottom bar names;
- it answers GET only, from the loopback only;
- every page reloads itself when the names change, so the browser follows your edits;
- `/orbis-headers.tar.gz` is the headers archive, made from the headers as they are now.

The first page asks every library once (on orbdata, about as long as `atlas-cli site`). After an
edit, only the edited library is read again. [preview.md](../preview.md) describes how the preview
is made.
