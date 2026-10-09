# The header and the live preview

## Header

**Header**, in the top bar (also **View > Header**), opens the Header workspace. It shows the headers of the selected
function's library as `atlas-cli generate` would write them now, your unsaved edits included.
Nothing is written to disk.

![libSceTiny's header as generated now, its asserts holding](img/header.png)

- The line under the title says whether the header's `_Static_assert`s hold: the header is
  compiled on its own by the pinned clang for the console's target.
- A picker chooses the file: the library's header and its other files (`libSceTiny.h`,
  `libSceTiny.names.h`).
- The header opens with its provenance block, and every declaration carries a link to its
  evidence ([What is generated](generated.md)).
- When the generator refuses (a name that conflicts with the measurement, for example), the refusal
  is shown in place of the header.

## Preview in browser

**View > Preview in browser** shows the site the way `atlas-cli site` would write it now, unsaved
edits included, and opens the selected function's page in your browser. The first time you choose
it, a small server starts in the orbatlas binary:

- it listens on `127.0.0.1` only, on a port the system picks, which the bottom bar names;
- it answers GET only, from the loopback only;
- every page reloads itself when the names change, so the browser follows your edits;
- `/orbis-headers.tar.gz` is the headers archive, made from the headers as they are now.

The first page asks every library once (on orbdata, about as long as `atlas-cli site`). After an
edit, only the edited library is read again. [preview.md](../preview.md) describes how the preview
is made.
