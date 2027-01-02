# orbatlas — architecture

How to use orbatlas is [the user's guide](guide/README.md); this page is how it is built.

orbatlas measures a platform's API from its own binaries, lets a person name what a measurement
cannot give, with the evidence beside every field, and generates the headers. It is the tool half of
ps4-abi. The data it works on lives in **orbdata**, and what it generates lives in **orbabi**
(ps4-abi decision-42).

## Layers, and what may depend on what

```
            ┌──────────── front ends ────────────┐
            │  orbatlas (desktop)    atlas-cli   │
            │        │                   │       │
            │     atlas-ui               │       │
            └────────┼───────────────────┼───────┘
                     ▼                   ▼
                  atlas-api  ◄──── atlas-fake (recorded answers)
                     ▲
                  atlas-app  (the Atlas trait over the domain)
                     │
   ┌─────────────────┼──────────────── domain ───────────────────────┐
   │ atlas-project  atlas-measure  atlas-choices  atlas-decomp        │
   │ atlas-generate atlas-external atlas-image    atlas-probe         │
   │ atlas-format                                                     │
   └──────────────────────────────────────────────────────────────────┘
```

Rules. `xtask check-deps` enforces them over `cargo metadata`, and the gate runs it:

1. **atlas-ui depends on atlas-api and nothing else of ours.** It never sees a domain type. What
   it draws arrives as atlas-api's types, and what it changes leaves as atlas-api's commands.
2. **atlas-api depends on nothing of ours.** It is types plus one trait, `Atlas`: queries (what a
   view shows) and commands (an edit, a save). The one application API, the successor of
   ps4-abi's `docs/serve-api.md`.
3. **atlas-app is the only crate that joins the domain crates.** It implements `Atlas` and owns the
   editing model: the session, revisions, one path for every edit (ps4-abi's abi-session).
4. **Domain crates never depend on atlas-app, atlas-api or a front end.** atlas-probe depends on
   nothing: it holds no platform knowledge (ps4-abi's rule). atlas-image is where the platform
   lives. atlas-project (the project file, the store, the pins: docs/project-file.md) depends on
   atlas-shared alone of ours (decision-3 amended: the platforms).
5. **atlas-shared holds the logic more than one crate below the API needs** (decision-3): the NID,
   sha256, the sizes of C spellings, an ioctl command, the SCE values of an ELF, the platforms,
   git without GIT_*. It depends on nothing of ours, and atlas-probe never depends on it.
6. **atlas-format holds measured/'s and hardware's format** (decision-8): measured/'s layout and
   its one loader (`layout`, decision-26: a library's files, one per kind of fact, assembled into the
   document every reader reads; docs/measure.md, "The layout"), the typed read models,
   the conventions (firmware table, roots, runs, other images, the comparison of two
   measurements), the schemas the writer writes and the validator. It depends on atlas-shared alone of ours, and atlas-measure,
   atlas-choices, atlas-generate, atlas-decomp and atlas-app may hold it.
7. **atlas-fake implements `Atlas` from recorded answers**, so the front end runs and is tested
   with no backend. A command it has an answer for is applied to an in-memory copy of the
   recording and bumps the revision; one it has none for is refused, never guessed (ATL-2.1). `xtask record` records them from atlas-app over synthetic modules, as
   ps4-abi's fixtures are recorded. A test holds the recordings to the trait: every query and
   command has one.

## The API

- **Queries** are pure reads, keyed by what they show plus the project's **revision**. An edit
  bumps the revision. A front end caches by (query, revision), so a view never shows state from
  before an edit as if it were current. ps4-abi's stale C cannot exist here. atlas-ui's views ask
  every frame, so they reach the project only through `atlas_ui::cache` (ATL-13): each query
  answered once per (query, arguments, revision); the desktop asks on a worker thread that owns
  the `Atlas` (which is `Send` for it), and a view whose answer has not come within a frame shows
  `Loading`. After an edit (ATL-38) a view keeps showing its answer from before, marked
  "updating…", until the new one comes, and a command made from it carries that answer's revision,
  so it is refused as `Stale`. The worker answers the view the edit was made from first, then a
  view showing `Loading`, then what answered cheap last time. Of the edited view's
  own, the first it asks after the edit is answered first, and the rest that have an answer to show
  wait for the frame after it, which may ask for the step the edit moved to, and then keep the order
  asked. That first one is the steps; after a click in the view, made while it is drawn, it is the
  reading, asked below the button, and the steps wait for it (atl-107.61); a query no view asked in the last
  two frames is dropped unasked; one that answered cheap last time is waited for within the frame.
  atlas-app reads again only what an edit changes: the edited function's progress alone for its
  views (the whole list's when the list is asked), the check over the measurements read once, the
  C only when what decomp is told changed, a function's manual page and header block generated
  for it alone, by the generator's own code (ATL-56.1), and nothing on a save.
- **Commands** take what they change by **identity**, never by position: a local is
  `(function, storage)`, not `(line, token)`. A command carries the revision it was made against.
  A mismatch is refused as `Stale`, and the front end reads again.
- **Answers** are typed. `Refused { field, why }` says which field of a form it is about, so the
  UI puts it there.
- **Function identity** includes an optional `image`, the same string path the measurement,
  store and reading sources use. `FunctionId::base` keeps the legacy library and NID (or
  `fn_<address>`) identity: an absent image resolves in the library's base image and writes no
  JSON field. `FunctionId::in_image` names an explicit image; equality, hashing and ordering
  include it. Resolvers that still use the base image call `require_base_image` before lowering
  the id, refusing explicit images with `alternate image not yet supported`. Commands, source
  forms check nested identities too. Open, C, listing and reading queries resolve the full id
  through `Workbench::function_measured`, retaining that measurement with the displayed function.
  `code::resolve_identity` is the address/NID identity resolver for opening, edits, MCP xrefs,
  commit ownership, review entries and the check's named source subjects. It receives the complete
  library measurement and the selected image view separately: shared exports retain their NID
  without borrowing base facts or addresses. Explicit-image addresses come from that binary's
  export table. Review and batch ownership use the configured store read only for that lookup;
  a missing binary cannot silently turn a shared export into an internal function.
  `code::measured_image` builds the complete view: alternate facts are retained only when recorded
  for that image; unmeasured globals, objects, kernel facts and caller runs never inherit the base's.
  Summary, call cards, type cards and call-site reads use the retained image too. MCP xrefs accepts
  optional image context through `Atlas::call_sites_at`, resolving address containment and callers
  in that same image. Alternate call-site reads use that binary's instruction scan; no base caller
  run is applied to it. The function image read views below describe the query boundaries.
  An unknown image or a function absent from that image is not found. Explicit-image previews
  show that function's C and reading. MCP's function read tools accept an optional `image`;
  their names/ form steps and submissions retain it too. Edits and source checks use the
  identified image. Function lists retain each export's recorded image and each internal start's
  resolved image. C, listing, follow and call-card destinations share `Workbench::jump_destination`:
  local jumps keep the caller image and main's first measured export alias;
  imports retain the target export's recorded identity at that same firmware before opening its
  binary. Unmeasured imports acquire an identity only after their binary confirms a function
  export; data objects never acquire function destinations. Menus use this same decision.
  Availability is separate: an unavailable callee keeps its identity in C and listing calls,
  cards and follow, with its concrete reason in call evidence, listing notes and follow text.
  Cards never reconstruct a base identity. Describe includes the same identity and reason in its
  unavailable callee context, checking code availability even when public forms need no binary.
  The describe queue
  carries these full identities into context, conversion and submission. Reading another image's
  annotations never adds a write target.
- **Call cards** retain their declaration, state, source and arguments when a destination cannot
  resolve. `CallCard::callee` is optional; the library and function labels are informational,
  never a substitute identity. `follow` retains the reason and `followable` is false without a
  destination. The GUI shows that reason on rest over the card and in its disabled Follow menu,
  preserving the card's facts in both C and listing. API consumers and fake recordings retain
  the absent destination. Known destinations with unavailable code keep their measured identity
  and inline availability notes. An unresolved import has no function availability note in C or
  listing; it may name a data object, and its refusal remains in the card and menu.
- **Jobs** (ATL-12) are what takes minutes: a store add, a library measured, measured/
  regenerated, a pull request reviewed (ATL-51: `review` and `review_detail` answer it once the
  job finished, or once it is listed, [below](#a-review-while-it-is-made-atl-10765); each side is opened as a project of its own, read only, so the check, the
  generation and the C go through one path); ATL-72: the working tree reviewed against HEAD (`ReviewChanges`, its saved files only, the session's unsaved edits named and left out, `Review::mine` what they change per platform and library and the commit messages) and committed from it (`Commit`: git in the project as the person, his identity and hooks, only the files reviewed, refused while a check fails, HEAD or a file moved since, or a file outside the data is changed), a library's C searched (ATL-59.12: Find over the
  whole library; the job reads the C on its own thread with a decomp of its own, reusing the C the
  session read, and the C it reads is kept by the session when it is finished; it runs beside any
  other job, changes nothing, keeps the revision, and `library_find` answers it). A job is started against a revision (`start_job`), watched through its `JobWatch`
  without asking the project, so a front end reads its progress every frame (in the row the job
  belongs to, ATL-55.10) and can cancel it, and then finished (`finish_job`): one that succeeded is applied and bumps the revision; one that failed
  or was cancelled changes nothing. atlas-fake replays recorded jobs line by line
  (docs/measure.md).
- **Another firmware** (ATL-55.11, board `Firmware`) is read, never named: `firmware_comparison`
  answers a library's functions at the project's firmware beside another's (the same, its facts
  differ with each fact, not at the other, only at the other), and `code_comparison` a function's
  C at both, aligned line by line; a firmware the library is not measured at is refused.
  `nid_of` (board `Unnamed`) answers the NID a name hashes to, so a name typed for an export is
  checked as it is typed.
- Every choice carries its source in the same command. A command that would leave a name
  unsourced does not exist.
  A model's reading is `Source::ModelReading { model, image, at, insn }` (owner, 2026-12-02,
  atl-107): names/ and annotations/ keep the model and the instruction it read, with its image
  and address. Evidence and review distinguish it from the person's reading (`Origin::Model`).
  `Source::ModelRun { model, run, tag }` is a model's too: a field's type by a value a console's run
  is known to have returned (owner, 2026-12-30, atl-107.94), or a constant's number by what the run
  printed beside what a person did or saw (atl-107.119).
  `Edit::StructureSize { layout, size, source }` gives a structure the size the library hands on with
  its pointer, `source` a reading of where that number is set (atl-107.95).
  Merging the batch accepts its choices; a model never sets ready.

## Function image read views

`Workbench::function_measured` selects the named image, or the selected firmware's base image
when `FunctionId.image` is absent. `code::measured_image` assigns each measurement to its recorded
owner: `only_in` on records, `image` on a scan, otherwise the image the document was measured
from. The `ABI-154` provenance recorded by `images::elsewhere` identifies a library measured
wholly from an alternate, so its unqualified sections belong to that alternate. Ordinary
multi-image documents keep their unqualified sections in the base. This applies to globals,
objects, kernel facts and caller relocations as well as functions and structures. Comparison
metadata records differences, not measurements of another image. Missing measurements stay
missing. No view borrows another image's facts, even when both binaries export the same NID.

Reads retain this view in `Shown::InImage`, including reads with an omitted image. Editing
resolves the function once in its named image before entering `Workbench::editing_image`.
Forms, editors, reasons and submission reuse that resolved function and its complete image view,
scoped to one workbench operation. Annotation-only submissions need no public names measurement
from another image. The scope restores the original measurement, version-check and progress
caches on success and refusal.
Older measurements are projected into that same image; base caller corpora and console runs
are not supplied to an alternate image's check. The domain's
ordinary names and annotation editors, source forms and evidence checks all see that view;
requests retain the explicit image through execution, including nested batches. Public layout
keys (`<library>:<nid>:arg<n>` or `:ret`) identify a library choice, not a function image.
Submission carries its image beside those keys through ownership checks, request lowering,
proposal lookup, layout operations and source verification. Key parsing returns only the
library/NID pair; it never manufactures a base function identity for a submission. Layout
and proposal caches are kept within the editing image scope because their keys omit the image.
Standalone layout commands and source forms, whose API has no image parameter, obtain the
owner image from the selected firmware's layout measurement. An explicit submission always
supplies its own image; an omitted image selects the base, and an alternate-only function is
absent there.

An alternate export's public choices stay in the library's existing `names/` file: its entry is
keyed by its chosen name's NID, with the existing version scopes, without a new image key.
Review resolves names entries in the image recorded by their function measurement, through the
same identity resolver as annotations, including ordinary corrections without model metadata.
Image ownership is resolved within one platform and firmware. Persisted readings retain their
entry's `when` scope: Save, check and review verify each firmware it covers separately, and a
successful quotation in one firmware cannot hide a mismatch or unavailable binary in another.
The existing scope resolver selects entries over every measured SDK arm; a set of variants can
replace the unscoped default throughout a firmware. Gate, Save, check and review use the same
persisted-source validation over the complete document and those firmware measurements. Review retains an owner for each
covered firmware when a names entry spans several images. Imported code context uses the
firmware being read, including comparisons, rather than borrowing a library's declared version.
Annotations remain bound to an exact image path and digest. The base keeps
`annotations/<platform>/<firmware>/<library>.yaml`; a new alternate file uses
`annotations/<platform>/<firmware>/<image file name>.yaml`, including the image's extension
(e.g. `libkernel_sys.sprx.yaml`). An alternate document belongs to the image, so its header
names the exact image path and SHA-256 and omits `library`. Every library measured in that image
loads, validates and saves that same document. The session owns documents once in a map keyed
by their on-disk path; libraries retain keys. Undo/Redo and submission trials snapshot and restore
that map, and an edit or restore invalidates every library cache using the changed document keys.
Image-editing scopes retain the exact document key resolved before projecting measurements,
including its platform and firmware; matching image bytes never selects another file.
Partial saves rebase written document keys in every library's history. Base files retain their
library header and separate paths. Review resolves each shared document's
entries across all libraries measured in that image, preserving each export's own library.
Identical bytes at different image paths keep separate files. Plain code/reading queries load these
read-only; editing forms register the selected document in the session, and only an edit marks it dirty.
Save, check and review resolve the file's path and digest to the same complete measured image view.
The shared persisted-source validator resolves ownership with an exhaustive match over
`atlas_choices::entries::SourceEntryKind`, the vocabulary used by the names and annotations schemas.
Public functions and their parameters, arity and errors use their function measurement; structures
and fields use their bound layouts, and function/field constant bindings use their targets. Objects
use their NID and optional exporting library, resolved in measured object records and the measured
binaries' SCE export/import tables. Annotation functions, locals, globals, image structures and fields,
and open-reading reasons use their document's exact image. Legacy names labels are refused by the
schema. An unresolved owner stays unverified and never acquires the base image.
Constant sets and values, type bindings, and bindings to libc parameters or returns are API facts
observed at call sites. Their reading may name any measured image on the covered platform and
firmware; verification opens that image, including a different library's measurement in the project,
and holds the address and quotation to its binary. These facts have no described-function scope.
A value of a set that is the type of a structure's field has one (atl-107.96): read in an image that
is none of the library's, it is held by `reading::field` to a function of the library that takes the
structure and that the image imports, and by `reading::follow` to a compare of that field, followed
from the call. `follow` has no walk of its own: `atlas_measure::reach`'s `Reader::known` says what
each register and slot holds, where an instruction writes, what a call leaves and where the code goes
on, and `follow` adds only which bytes the import gave, which registers were loaded from them, and
which may hold an address of the structure that a call handed back. A function that has the structure
of its argument filled is read from what calls it in the image. The imports are held to the
measured ceilings of the platform and firmware, as the reach files are. The
image is a measured one or a system library of the store by its file name. Where
only fields use the set, or nothing measures the image, a source that breaks this is a fault; a set
that a parameter, a return or a binding has too keeps the rule above for its measured images.
For image-bound entries the validator binds the reading to its owner before reading the binary. `code::canonical_image` compares the historical SDK stem and `.sprx` filename as one
identity, preserving alternate suffixes; `code::measured_image` projects the resolved owner's image
for instruction verification, including images under `other_images`. Verification sessions retain the
complete measurement and use the same path-keyed annotation resolver as reads, edits and Save,
so quoted alternate callee labels come from the alternate document. A quotation made before its symbol
had a name holds after it: `fn_1310` where the listing now prints that function's label, and a NID, in
brackets or beside another export's NID, where it prints a name. The image says which address the
quoted spelling is of. A quoted name or label that no longer stands is refused. Gate, check and review treat a
source image outside an image-bound entry's owners as a contradiction even without a store when
the measurement identifies those owners; unavailable evidence remains explicitly unverified.

Binary reads and read-only annotation loading
use the selected image's path and SHA-256; reading annotations adds no session write target. Cache keys
retain the full function identity and image digest. `code::ReadKey`, constructed by `Code::key`,
holds the selected image identity, digest and session revision, plus the revisions of imported
libraries whose choices decomp reads. The C (`Open::c`), standalone facts and open decompiler
state share it; the decompiler's own session handle includes the image identity too. Identical
bytes at different image paths never share a read view. Detached Find C carries the same key
and is adopted only while it is current. The measured pointer-access scan, reach scan and
pending-local C trials use this key as well. Byte-only image and string-name caches use its
image identity and digest without a choice revision. Session-owned image projections are
shared across function reads at their `ReadKey`; superseded revisions are released.
Imported listing destinations share their library documents and image projections,
including the imported library's revision in their keys. Caller-owned documents and temporary
editing scopes are projected independently. The pointer-access scan opens one image view and
looks up each function's bounds in its sorted list, without reopening per function. These caches
reuse the same ownership projection; they never add another image's facts to a view.
API and MCP per-function reply caches keep the full `FunctionId` and revision of the opened
measurement snapshot. Persistent corpus C is a
historical answer, validated against what the selected image is told before it enters the current
C cache; system-library base and alternate images never use that persistent cache.
Legacy base NID aliases keep their measured
addresses and argument names; explicit exports resolve their starts through their own binary's
export table. Listings format the retained view, including argument measurements and SDK gates;
an export without a measurement in that view gets an address-only record.

| Atlas reads | Image resolution |
| --- | --- |
| `function_c`, `listing`, `reading` | `shown_function` resolves the full identity through `function_measured`. Decompilation, listing notes, export aliases, evidence, labels, locals, globals, internal prototypes and open reasons use the retained view and its annotations. |
| `call_card`, `listing_card` | The caller and target facts come from the retained image. Destinations use the same jump resolver as C, listing and follow; same-code augmentation is base-only. |
| `summary`, `type_card` | Global accesses, stack protector, instruction effects, syscall facts, caller counts, reach cache and described types use the retained view. Public constant-family notes remain library choices. Same-code augmentation is base-only. |
| `call_sites` | Validates the full identity. Base NID xrefs retain the corpus index and tagged per-caller run records; alternate and internal xrefs scan the selected binary's calls, tail calls and address references, without base caller runs or navigation targets. Cross-image caller corpora are not inferred from a base NID match. |
| `call_sites_at` | An omitted image uses base `function_at`, then `call_sites`. An explicit image resolves address containment and validates the containing function in that image before asking `call_sites`. |
| `data_xrefs` | Resolves the selected firmware's measured image through `function_measured`, then reads the same global-access records and overlap rule as Module state. It retains accesses without a recorded function and missing widths/kinds, bounds rows with a total and truncation note, and needs no binary scan or decompilation. |
| `kept_c`, `kept_current` | Explicit images are validated through the same resolver. Persistent kept C belongs only to corpus images; a system-library function returns not found. |
| `preview_url`, `preview_page` | Explicit identities are validated through `reading` and encoded in the URL. The encoded route reads `function_c` and `reading`; legacy base URLs keep the generated site route. |

Code menus (`token_menu`, `listing_menu`) and editing forms (`customize_form`, `split_panel`, `internal`, image structures, names/ steps,
declarations and sources) resolve their full function identity, as do `source_form`,
`check_source`, `submit_function` and review function detail. Submission validates the resulting
choices and references in that image and restores a refused trial completely.
Write paths receive the image with the request and retain it beside public layout keys through
forms, proposals, submission and execution; those keys identify choices, not binaries. Standalone
structure and field requests resolve their owner from the selected firmware's measured layouts.
Persisted structure and field sources inherit the images of their bound layout keys, and field
bindings inherit their structure's owners; validation uses an entry owner's image, never an
arbitrary image claimed by its source. Save, check and review share that rule. Cross-platform
copies remain base-only because their format and comparison context have no alternate-image
selector, and model submissions refuse copies. Fake command replay remains base-only because
its recordings cover base edits. Function lists and the describe queue supply identities for
alternate-image reads and writes. Copies and the remaining previews retain `require_base_image` refusals before
lowering explicit identities, including nested ones. The guarded query groups are:

| Atlas queries | Scope |
| --- | --- |
| `constant_family` with a nested bind, `constant_argument`, `constant_headers`, `arg_values` | Constant editing and binding forms. |
| `trial`, `global_proposal`, `preview_edit`, `result`, `pages_of` | Editing previews, proposals and generated names/ declaration or manual material. |
| `pointer_targets`, `other_sides`, `code_comparison`, `platform_code`, `code_pairs` | Pointer navigation and comparison. |

Queries without a function image context retain their own scopes. `functions` and public
`function_list` rows use the selected firmware's complete measurement and each export's
`record_image` owner; base rows retain omitted images. Internal lists scan the base and each
image owning measured functions, resolving starts against that same complete measurement.
Each image is read independently: an unavailable image never discards another image's rows.
`FunctionList::unavailable_images` reports the library, platform, firmware, image and concrete
reason separately. Public lists retain measurement-only rows even without their binaries;
internal lists retain starts from every readable image. Set lists aggregate these diagnostics
and retain readable members when another member's library cannot open at the selected firmware;
that diagnostic has no image spelling when no selected measurement identifies one.
MCP serializes them, and the GUI displays them beside the list.
`function_at`, `touches`, `pointer_accesses`, `module_state`, `range_steps`, `range_detail` and
completed `library_find` jobs use the base library. `next_function` and `next_function_after`
retain resolved image identities in their graph vertices and answers. Layout, constant, header and manual queries use public
library keys. Version, firmware and platform comparisons open each labelled side's measurement;
review and pull-request queries open their sides separately. Project metadata, inspection and
hashing queries have no function-image measurement.

| MCP tools | API resolution |
| --- | --- |
| `function_c`, `function_asm` | Optional `image` stays in `FunctionId` through `function_c` or `listing`; the text cache retains the full identity. |
| `function_steps` | Measured exports use names/ `steps` and `reading` in the identified image; internals and exports without measurements there have reading rows only. |
| `submit_function` | Optional `image` stays in the submitted `FunctionId`; every edit retains its own full identity. Applying uses the API gate and Save; `dry_run` uses that gate's pending-edit preview and restores it. |
| `assembly_range` | A bounded instruction range in the session's library image, through the ordinary range listing and evidence alignment check. Lines retain function ownership or explicitly say outside any function; following function starts are reported boundaries. |
| `xrefs` | Full `FunctionId` goes to `call_sites`, or address and optional image to `call_sites_at`. With `data: true`, address, size and limit go to `data_xrefs`, named by Module state's shared function naming. Data mode excludes function. |
| `list_functions`, `next_function` | Image-aware API function lists and queue; `list_functions` accepts `view=internal` for internal starts. Answers retain each function's image; no separate image filter is needed. |
| `types`, `globals` | Public layouts and base module state, respectively. |

## The front end (atlas-ui, egui)

- **Views in fixed columns** (ATL-55.5, decision-16, docs/ui/redesign.md 4). The `Shell` block
  draws one top bar (orbatlas, the workspaces, the context line of what is looked at, the unsaved
  edits, Save, the palette's key) and, under it, the workspace's columns: the **queue** (folded
  to a 52-point rail while an item is worked on, opened by its button, ⌘L, or by itself once the
  item is ready), the **material**, the **result** and the **evidence** of the current step; the
  queue and the evidence never show together. FreeBSD's page is drawn in the evidence's place; a
  panel that edits (Rename or retype, Name it, Split, Name this function, a source, a family, a
  field) floats over the columns in one window, `blocks::FloatingPanel`, never modal, staying open
  whatever the code view shows (owner, 2026-10-15; docs/ui/differences.md A12). `atlas_ui::workspace` says which view is which column of which workspace (Functions,
  Structures, Constants, Module state, Project, Header, Review); a view is drawn in the rect its
  column was laid out at, and the views whose own list, subject and steps were three panels
  (Structures, Constants, Module state) draw them into the queue, the material and the result.
  Nothing of the layout is saved. egui_dock, its saved layouts and Reset the layout are gone.
- **Selection is shared.** Choosing a function, a structure or a set in any view makes it the
  current subject, and every view shows its side of that subject. No view reaches into another.
- **No keyboard-only features.** Everything is reachable with the mouse: Save in the top bar,
  context menus on every token, buttons in each view, and the command palette (the top bar's
  "⌘K: anything else"), which finds every command of `shell::COMMANDS` by its title with its key,
  if it has one. There is no menu bar (ATL-55.11). The keys are the platform's standard ones (⌘S
  save, ⌘Z undo, ⌘F find, ⌘K the palette, Esc closes, arrows move, Enter opens, `?` the shortcut
  sheet). The key map is data and can be changed.
- **Components, one each:** `Chip` (a source), `Badge` (a state), `Card`, `StepList`,
  `SourceForm`, `Dialog`. They are drawn from a `Theme` of tokens (colours, radii, spacing, fonts), the
  canvas designs' tokens. The code's tokens, menus and cards are blocks since ATL-55.7 (below).
- **The redesign's atoms** (docs/ui/redesign.md, ATL-55.2) replace them stage by stage: modules
  of atlas-ui, `theme::tokens` (the boards' colours, spacing and text, the two destinations, the
  source kinds) and `atoms` (Tag, Badge, KeyHint and HintRow, DiffLine, Button, Field with
  its inline refusal). They take plain data and return what the person did; they name no atlas-api
  type and write no colour of their own (tests/gallery.rs holds both). `gallery` draws each in
  every state from hand-written view models (`cargo run -p atlas-ui --example gallery`), and its
  snapshots (crates/atlas-ui/tests/snapshots/) are held pixel for pixel as the guide's images are.
  Their first **blocks** (ATL-55.3, `blocks`): `Confirmation`, the strip above the view an edit was
  made from with Undo, and `Refused`, a refusal beside the control that caused it; the status bar
  says no refusal. ATL-55.4's: `StepCard` (the one next step: a question, the proposal, who says
  so, the after-preview, typing one's own, a refusal in place, the ways on where the tool cannot
  finish the step, one button bound to Enter), `StepList` and `ResultPanel`, which replace the
  Steps panel; the view maps atlas-api's answers to them in `views::step_model`. The result is
  `Atlas::result`, a function's lines of its header and its manual page by the generator's own
  code (`function_block`, `manuals::page`, with the preview's FreeBSD pages), and the after-preview
  is `Atlas::preview_edit`: the command's own requests run over the session and the session, its
  revision and the caches put back, so nothing of the trial is kept. The steps a viewer skips are
  the viewer's, kept with the app's settings. ATL-55.5's: `Shell`, held to the same rules (no
  atlas-api type, no colour of its own), with a gallery section of its states. ATL-55.6's:
  `Queue`, the groups of a workspace's queue (conflicts first and only when there are any, your
  move, later, ready, not yours), each row with what is left of it, its scope and its search;
  Functions, Structures, Constants and Module state draw their lists with it. What is left is
  `ListRow::left`, a function's steps not done by kind and position, made by the steps' own path
  (`steps::left`, which reads only their states) once per revision of a library's marks, and
  worded by `words::left`. ATL-55.7's: `CodeView` (the code line by line, a `LayoutJob` per line
  kept until its tokens or their looks change, only the rows in view drawn, its lines marked:
  the current step's places, what the last edit changed, what a pending edit will change, a
  selection; folds that say how many lines they fold; Find; a brace's other end) returns what the
  pointer did, and `views::code` turns it into `CodeAction`s and applies them: the block acts on
  nothing. `TokenMenu` (fixed groups Name, Go, Use, Copy; the destination's badge; an item it
  cannot offer listed with why), `HoverCard` (a call, a function with no name yet, a type) and
  `EditPanel` (Rename or retype, Name the global, Split, Name one value: fields with their
  refusals, a proposal, quick picks, the source as one line, how many lines change) are the code
  view's. A call followed shows the callee's code under a banner while the step and the evidence
  stay on the function worked on (`CodeView::followed`). A local's pending name and type are
  `Atlas::trial`'d as they are typed and the code is their preview; a line is cited for the step by
  the address of its first instruction (`CodeLine::addresses`). The old `Theme` the views still draw from is made from the tokens
  (`Theme::of`), so every view on a stage's screen draws the boards' colours and text sizes.
- **Words** (ATL-55.3, `atlas_ui::words`): the vocabulary of docs/ui/redesign.md section 3 in one
  place. atlas-api carries ids (a list group, a step's kind and position, what a declaration rests
  on, a menu item's action, an edit, a library's tally) and atlas-ui words them; the backend's free
  text, and what the data holds, is drawn through `words::plain`, which takes decision and task ids
  off it and says the internal terms in plain words, the precise wording on hover. The material
  (the C, a header, a manual page) is the tool's output and is drawn as it is; tests/plain.rs walks
  every view and holds the rest to it. Since ATL-55.12 the step card and the evidence are made of
  facts (`atlas_api::facts`): a step's `Reason`, what is open of it as an `Element` with the `Way`s
  that could settle it, who proposes a value (`By`), and each evidence entry (`EvidenceEntry`: a
  `Fact`, who says so, `Where` it is seen as a jump target, the backend's precise wording for the
  hover), arguments counted from 0; `words::facts` words them as the boards do, arguments from 1,
  and the plain check holds the card and the evidence to no key of measured/, no `#0` and no
  firmware tag. ATL-55.12b carries the rest of the Functions screen the same way: a step's
  value (`Held`, the step list's rows), why the header writes less (`FunctionResult.left_out`,
  the result's status line), ready's evidence by source (`Fact::Sourced`), ready refused while
  the header would write less than the entry says (ATL-61, `Reason::NotReady::writes_less`: the
  header's line, each argument it leaves out, what it waits on, by the generator's own
  `Carried::writes_less`, the verdict check's `ready-but-unspecified` and the mark's refusal rest
  on), worded beside the ready step with the step that settles it, a caller's site as a jump
  (`Where::Site::opens`); the evidence column keeps to the step, the facts of the code open from
  their line over the C.
  ATL-107.3 shares the step list's labels and held values, plain vocabulary, default step
  selection and reading-row text through `atlas_api::words`. The GUI and CLI both call these
  functions; UI blocks still take plain strings.
- **Stage 6** (ATL-55.8): the material follows the step (`workspace::MaterialChoice`: the manual
  page for a documentation step, the code for the others, the person's choice holding for the step
  it was made at). `ManualPage` draws the function's page section by section from the result's
  page (`views::manual_material`), the step's sections filled in place: FreeBSD's paragraphs, or
  an errno-wrapper's errors with the values returned (decision-17), ticked as the viewer's own
  until the card's one button takes them (`Edit::Carry { chosen }`), what the code says, the
  person's own text and pages. `FreebsdPage` is FreeBSD's page on demand in the evidence's place,
  section by section with what the function's page takes of each, or, where none matches, the two
  ways on; a page an evidence entry leads to is read there by the `ManualView` reader. **Both**
  draws the assembly beside the C (the material taking the evidence's width, `Shell::wide`), a
  line clicked on either side outlined with what it came from on the other (`CodeLine::addresses`),
  an instruction cited for the step from its menu.
- **Cross-references** (ATL-59.10–59.12): a global's Show every function that touches it lists,
  in the floating panel, each function and its accesses (`Atlas::touches`, measured/'s globals
  scan, a kind it does not classify said so); the facts line and a function's card say when no call
  site of its library calls it directly (`Summary::direct`); Find over the whole library is a job
  (`Job::Find`) in Find's own row, matched by the code view's own test (`atlas_api::finds`).
  **Call sites** (ATL-84), the material's fifth choice, lists every call site of the function by
  source (its own image, the other libraries, each caller corpus) from the cross-reference index
  and the measurement (`Atlas::call_sites`, asked when the tab is shown, nothing decompiled), each
  with what its run recorded or why none did; a site clicked shows its caller's code at the call as
  a call followed is, decompiled then and kept. A corpus image is a library of its own
  (`CorpusImage`, `corpus:<id>/<image>`), its code read from the store's corpus as a library
  nothing measures is: read only, the libraries' names applied to its calls into them. So is a
  system image whose library's name opens another file (`SystemImage`, `image:<console path>`,
  atl-107.91). A corpus image's C is
  kept across runs by atlas-app (`kept_c`, `~/.cache/orbatlas-c/<sha256>/<address>.json`, local
  only, never in a project or a repository), keyed by the image and address, the decompiling
  code's digest (an entry of another is dropped) and what decomp is told of the image (one told
  otherwise is shown, `Atlas::kept_c` / `kept_current`, while `function_c` decompiles it again).
- **The same code** (ATL-100.7, decision-31 points 3 and 7): `Summary::same` and `CallCard::same`
  (`SameCode`) are the exports of the platform's firmware in the function's class of measured/'s
  identity kind, each at its level against it and, below identical, the references that differ;
  atlas-app reads the class file and the image files once each (`same_code::Read`) and lists
  only what the files write of the function's relation to each (its own row against the class's
  first member; the first's against every other export), counting the rest. The facts line says
  the first match first, the facts under it every match with what differs, a call's card a box of
  them. A match is evidence and never a name: no proposal and no edit comes of it.
  `OtherSide::code` (`CodeThere`) is the export's code on the other platform against this one's,
  read from both images when the side is asked (`same_code::code_there`), never written, and
  said on the step card's side of that platform, with the texts taken as the same string
  (`CodeThere::texts`): bytes an instruction reads itself, and a text under 4 characters, are data,
  whose sameness is not shown. `Atlas::code_pairs` (atl-107.73, `CodePairs`,
  MCP's `code_pairs`) adds to that same comparison the instructions in pairs by their offset and
  both sides of each reference that differs, each side listed in its own platform's context,
  so a source there quotes it as it is. The other side is a library of its own
  (`Session::open_beside`, `begin_beside`), read from its files and read again when they change, so
  the session's unsaved edits there are neither read nor touched; what the pairs open is let go of
  when another library is current (`Held::let_beside_go`).
- **Stage 7** (ATL-55.9): Structures, Constants and Module state on the same blocks. `ByteMap`
  (a structure's bytes, what touches each, a shade per field, the step's bytes outlined),
  `FieldTable` (offset, bytes, the field's declaration, what the code does there; a click or a
  right click on a row), `EvidenceColumn` (the step's entries, each with who says so and where it
  is seen) and `ChoiceCards` (one question, its answers as cards, the chosen asking its fields)
  take plain data as the others do. Structures holds the API structures alone: its steps are
  `Atlas::layout_steps` with a proposal each (`StepItem::proposal`, the edits it makes), its
  queue rows say what is left (`LayoutRow::left`), and the card's after-preview is
  `Atlas::try_edits` (the edits run and put back, the header's lines that change). Module state
  holds the image's structures, its named globals and the ranges the code touches
  (`Atlas::range_detail`: a range's accesses and the functions that make them); it has no order
  and no ready, and the proposals it shows are optional, a dismissed one the viewer's own until
  a new measurement. Constants is the arguments callers pass numbers to and the families of
  names, each argument's steps (its names, where they apply, each value with no name, ready)
  and its header fragment with its call sites as they will read; a new family is the
  `FamilyPanel` in the floating panel. Since ATL-59.23 (decision-19) the fragment is the
  generator's own lines of the set (`ConstantSet::header`, `constants::set_block`): its family's
  `#include` and the person's `#define`s, written after the prototypes. A number of the C is read as its family's name, or
  given one of one's own, from its menu; a global opens Module state on what it is part of.
- **Stage 8** (ATL-55.10): Project, Header and Review. A long job runs in the row it belongs to,
  with Cancel beside it (`JobRow`; `views::jobs` reads its watch every frame and finishes it once):
  a library's Measure, the measurements' card's Regenerate, a dump or a title under the store,
  a review under its pull request; no window opens for one. Project's material is where the viewer
  left off (`InfoCard`), the measurements' card, the sets and the libraries counted by the queue's
  groups (`TallyTable`; `LibraryProgress::tally`, `ProjectProgress::sets`, each counted from the
  session's marks by the queue's own path, ATL-78); its result is what orbsdk gets, Preview in
  browser, what is looked at (the firmware the names are for fixed: `ProjectChange::Firmware`
  refuses another once the project has one, `Projects::create` takes a `NewProject` with its store and firmware) and where
  the files are. Its dialogs (`DialogCard`) are drawn in the result's place; another store is
  read before anything changes (`Atlas::store_at`). Header lists its file's declarations
  (`ItemList`; `HeaderPreview::declarations`, each the generator's own lines of it, whether its
  line says less than its entry), draws the file whole (`FileView`, only the rows in view, its
  repeats folded saying how many lines) and the declaration selected (`InfoCard`, the
  `EvidenceColumn`). Each declaration carries its evidence as facts (`HeaderEvidence`): the
  name's hash, sourced choices, measured argument bounds and structure accesses, with their
  source, location and precise detail; atlas-ui words them (ATL-59.19). Evidence is shared
  immutably across cached replies at the same revision. Locations follow each record’s `only_in`
  image where present; argument-flow sources carry structured callees and attribution from the
  proposal producer, independent of their prose. Review's queue is the pull
  request, its review's row and its changes; its
  material what a change does to the header, the manual page and the C; its result the verdict,
  the checks (`CheckList`, worded from `ReviewCheck::found`, facts: files, conflicts with their
  entry, code and NID, files no longer generated, measured/ remade, console runs) and why it
  fails. `Shell` gains a fixed queue (never folded), a result of its own width and no Save where
  nothing is saved.
- **Stage 9** (ATL-55.11): no menu bar, no notes bar, no status bar. `CommandPalette` (board
  `Palette`) is drawn over the columns by `overlays`, its content made by `views::palette` from
  atlas-api's answers: nothing typed, the step card's own button and Skip (`FunctionView::offered`,
  pressed through `FunctionView::asked`), Undo, Save, Show and Go to; typed, the queue's functions
  found by `function_list`'s search, their FreeBSD pages (`pages_of`) and the commands by title;
  an address typed (`fn_<hex>`, `0x<hex>`, ATL-103), first, the function of the library's image it
  lies in (`Atlas::function_at`: `.eh_frame`'s bounds, opened where the listing's own
  `listing::target` and `place_of` lead a call to its start), read as a call followed is, or in
  its row why it lies in none.
  `ShortcutSheet` is the `?` key's. What a command says (the status) is a neutral strip where the
  confirmation is; what opening the project noticed is a strip leading to Project. Board `Saving`:
  `UnsavedList` under the top bar's unsaved edits (the window's own words of each edit, Undo on the
  last), `AskCard` for Discard all (asking twice), for leaving with edits (`quit`) and for a save
  refused, said under Save. A save writes every file whose check passes (ATL-62): the history keeps
  the edits of a file refused, in their order, laid over by what was written (`History::saved_but`),
  and `History::last_save` says what it did (`SaveReport`: each edit written or not, each file
  refused with why, its contradictions with the step each is fixed at, and the edit that last
  changed it); the card under Save says it with Go to it and Undo that edit, or what Undo takes back
  first where that edit is not the last; a file changed on disk is written over only by its
  Write mine over it (`Save { confirmed }`). Board `States`: an `InfoCard` says why a screen is
  empty and the way on (no project, nothing named, nothing of your move, a function that cannot
  be shown, a search that finds nothing with its close matches), and `views::unread` says what did not load. Board
  `Firmware`: `FirmwarePick` under the context line; another firmware read takes Functions'
  columns (`views::firmware`: `CompareList` of `Atlas::firmware_comparison`), one compared marks
  the queue, the result (`ResultPanel::compared`) and the code (`CodeCompare` of
  `Atlas::code_comparison`). Board `Unnamed`: a name typed for an export is checked with
  `Atlas::nid_of` on every letter; the name step's one proposal is a list's name that hashes to the
  NID (`Session::proposed_name`, decision-20): ps4libdoc's (external/), else ps5rs's
  (external/ps5rs, atl-107.78: the names ps4libdoc lacks, taken by `atlas-cli external-ps5rs`; the
  names of an image's exports are read through `atlas_external::known`, which keeps each name's list
  beside it for the queue, the name step, the evidence and the headers to say; a name in the C's text,
  the assembly or the cross references does not say its list), else zecoxao/sce_symbols',
  read at run time from its pinned checkout and never kept but as a name a person takes into
  names/ (`By::SceSymbols`, its commit). The queue lists a function only sce_symbols names by its NID until then, and
  its search finds it by the name proposed.
- **Projects** (ATL-64): the desktop opens and makes projects through atlas-app's `projects`
  (`AppProjects`, atlas-api's `Projects`, as atlas-fake's `FakeProjects` answers it), and with no
  project open its window is over `projects::Closed`, which refuses every question of a project (so
  Project says No project is open) but reads a store and hashes a name; `atlas_ui::start` starts it
  at Project. A project that measures nothing opens with no library (`App::opened`); its session is
  on a platform (`Inputs::platform`, reading `measured/<platform>/` and `names/<platform>/`), and
  its unmeasured libraries are its store's of that platform's firmware.
- **Both platforms in one project** (ATL-66.5, decision-20): `Project.platforms` lists every
  platform the project holds with its firmware (its `store.needs` firmware groups, PS4 where it
  measures PS4); `ProjectChange::Firmware` of a platform it does not hold joins it, written into
  `store.needs`, its firmware fixed from then on. `Atlas::select` puts the session on another held
  platform (refused while a file has unsaved edits) and bumps the revision, so every query answers
  for it with no parameter of its own: the workbench reopens on `measured/<platform>/` and
  `names/<platform>/`, the preview reads them and generates the platform's tree
  (external/freebsd-man stays the transposition of PS4's names: a PS5 entry carries a FreeBSD
  section PS4's names transpose, or is refused as not transposed).
  `ListQuery::on` narrows the queue by where a NID is exported among the platforms held, and
  `Atlas::other_sides` answers a function on each other platform: its measurement there compared
  fact by fact (compare.rs's `facts_differ`, the firmware comparison's), else whether the store's
  images of that platform export it. atlas-fake keeps a recording of the project on each other
  platform (`Recording::platforms`, recorded after `select`) and swaps to it. The top bar's context
  line (`PlatformPick`) and Project's platform select both call `AtlasUi::select_platform`; the
  platform chosen last is the viewer's (`reopen::Chosen`). A job takes its project's directory as it
  was when the project opened, so a project entered later never receives what it writes.
- **An entry taken across platforms** (ATL-66.7, decision-20): `OtherSide::entry` says what the
  other platform's entry of a function holds (`EntryHolds`), whether it is judged ready there,
  and how this platform's entry stands to it (`HereHolds`: nothing, its own, taken), where the
  function is measured there and its entry holds more than its name; `Edit::Take { function, from }`
  writes it here in one edit (one path, `atlas_app::take::offer`, makes both): the entry as it
  applies at that platform's declared version, its sources kept, `from` naming the platform, its
  `ready`, `note` and `when` not taken (this entry's note and `when` stay), with the structures
  bound to the function that this platform has no entry of. The session holds it to this
  platform's measurement by check's rules and takes it back where check finds a contradiction it
  did not find before, the refusal naming the measurement; Undo takes it back whole. The other
  platform's names are read from its file on disk (`Held::names_on`, once until a job or a
  selection). The step card draws the take beside the side (`blocks::SideTake`); atlas-fake marks
  the side taken, and its recording `both.json` (tiny measured on both platforms,
  `atlas_app::tiny::both`) holds the takes each way and one PS5's measurement refuses.
- **A take is a copy** (ATL-70, decision-20): an entry naming `from` is what was taken, compared
  part by part with what a take of the other platform's entry writes now, its structures taken
  with it included (`take::offer`): unchanged it is `HereHolds::Taken`, else `Changed`, the step
  card and the comparison saying the other platform's entry changed since it was taken with Take
  it again (a take replacing the copy and the structures it took). No key records the take, so an
  entry taken before is read the same way. An edit that is no take and changes a part a take
  writes drops `from` (`take::settle`, run after every request in `App::run`), the entry this
  platform's own. One take is one unsaved edit: `unsaved::file` counts every part a take wrote,
  the structures with it, as one part `from`. `check` fills a PS5 entry from no PS4 entry (its
  `--ps4-names` is gone). A take of an entry not ready on its own platform is marked so.
- **A take sent from this side** (ATL-73, decision-20): where the other platform measures every
  fact of a function the same (`OtherIs::Same`) and holds nothing of its own of it (nothing past
  its name, or this entry taken there before and changed here since), `OtherSide::send` offers
  this entry there and `Edit::TakeThere` writes it into that platform's names file without
  switching: `take::offer` with this platform as the source, ready there where it is ready here,
  and `Session::take_entry` run over that file and its platform's measurement (`Session::across`,
  opened beside the session and swapped in for the take by `Session::on_across`), so check holds
  it there. That file is the session's like any other: its unsaved parts (one take, one edit,
  `UnsavedFile::platform` naming it), Undo and Redo (`Edits::across`), Save and Discard. The step
  card, the done card and the comparison draw it as a `SideTake` beside the take.
  A take, either way, is held to the save's own check of the file it writes (`Session::save_check`),
  so it is refused when it is made, never at the save; a `see_also` naming a function that file's
  platform does not declare yet is said before the click (`EntryThere::needs`, `EntrySend::needs`:
  the button says what it needs first and cannot be pressed, each function opens from the card)
  and refuses the take naming it. What another platform's file declares beside it is read from
  that platform's libraries.
- **A tree per platform** (ATL-66.6, decision-20): atlas-generate's `platform::Target` is a
  platform's tree (`orbis`, `prospero`: its include/ and man/ directory, its macros' prefix, its
  `.Os`, whether it has a kernel error map), read from what a measurement names
  (`image.platform`) or where a root lies (`measured/ps4/`, `measured/ps5/`); a root holding the other platform's
  image is refused. `outputs::trees` and `outputs::manual_trees` run the one generator once per
  platform the data holds (`Paths::targets`, `Paths::on`), `reader::sites` reads a site per
  platform and `site::render_all` renders them as one: a page of both (a function's, a library's,
  a type's, the index, the changelog) has its crumbs and title once and a section per platform, a
  function's side by side. One platform's site renders as before.
- **The common headers** (atl-107.112, [the user's guide](guide/generated.md#the-common-headers)):
  `outputs::trees` ends with atlas-generate's `common`, `include/orbabi/`: a header per library that
  includes the console's own and declares nothing, and `libraries.json` with the real names. It
  reads which headers were written and each library's `core.json`, never a names file. A PS5
  library is paired with a PS4 one of another name by its measured file (`<X>.native.sprx`) and a
  shared NID, so no list of pairs is kept.
- **PS4 beside PS5** (ATL-66.8, decision-20): `Atlas::platform_comparison` answers a library on
  the session's platform beside another the project holds, every function of either with each
  measured fact on both (`FactOnBoth`: the record's facts and the layouts reached through its
  arguments, by atlas-format's one rule; `other_sides` names the facts that differ by the same
  `compare::facts_on_both`), the measurements compared once until a job or a selection
  (`Held::other_facts`); `Atlas::platform_code` a function's C on both, aligned by the firmware
  comparison's own `compare::code_rows`, the other platform's image decompiled told this
  session's names. The context line's `PlatformPick` offers Compare with, and the palette Compare with PS5 or PS4
  (ATL-71, where the project holds that platform and the session is on the other); the comparison takes
  Functions' columns (`views::platforms`, the `Firmware` board's blocks: the banner,
  `CompareList` with each row's facts on both, `InfoCard`s, `CodeCompare`) and takes the other
  platform's entry with `Edit::Take` by the step card's `SideTake`.
- **Prose** (manual pages, FreeBSD's pages) is rendered by mandoc to Markdown. Every page in the app
  is drawn through one path: the page reader (`views::manual`, an evidence entry's page), the
  material's page and FreeBSD's page on demand read that Markdown back into `blocks::Prose` (paragraphs, tagged entries, items, displays, SYNOPSIS's lines)
  and draw it with the structure mandoc gives it, the offered paragraphs of FreeBSD's page too; the
  result and the after-preview draw the page block by block (`prose::page_blocks`), each block
  marked as a difference marks a line (a paragraph, an entry, a display line changed, put in or
  taken away), and fold by block. A line keeps its `man:` links as spans (`prose::Line`); the
  reader draws them in the link colour, each a link widget over its span, and follows them with
  Back. Every line is a selectable label, so a selection runs across paragraphs and sections
  (egui's selection across the labels of one layer) and copies what is shown.
  Flex or grid layout, where a form needs it, comes from egui_taffy.

## Tests

- **Domain:** unit and integration tests on modules the tests compile (ps4-abi's rule: no console
  binary in a repository). `atlas-testkit` builds them from synthetic C with the pinned
  LLVM (decision-2).
- **API:** the recordings are the contract. atlas-app must still produce every recorded answer,
  and atlas-fake must answer every query and command.
- **Front end:** egui_kittest drives atlas-ui over atlas-fake by accessibility labels (right click
  a token, Esc, the menu is gone). Every check has a control that fails when what it tests is
  taken away. atlas-ui's tests/guide.rs draws the user's guide's screenshots over tiny's
  recordings in the shell's columns; `cargo xtask screenshots` writes them into docs/guide/img/,
  and every other run holds the committed images to what it draws, pixel for pixel (ATL-33).
- **Data** (decision-22): the tests read orbdata at its clone's HEAD (`[reference]` in pins.toml
  says where the clone is, never a commit; `atlas_testkit::reference` reads the committed state
  through git, never the working tree), and hold it to rules only, each with a control that a
  planted broken copy fails: check passes on every names and annotations file, every file reads in
  orbatlas's schemas, and include/, man/ and the site generate from it, the same twice, the
  headers compiling for the console. A test about one entry's content runs over synthetic data
  (`atlas_app::tiny`, the testkit's modules and fixtures), never over an entry of orbdata.
  Recordings (atlas-fake's, the generated outputs' `tiny-outputs.sha256`, the guide's and the
  gallery's images) are made from synthetic data only and change only when code changes. A data
  change that breaks a rule is a bug, in the data or in the code; an older orbatlas commit may
  fail on a newer orbdata.
- **Store tests** (`cargo xtask store-tests`): every check that HEAD reproduces from its inputs:
  `measure --all --check` from the owner's store gives HEAD's measured/, every file of HEAD's
  measured/ is at this orbatlas's digest of its kind (decision-26), and external/ and
  measured/<platform>/hardware/ are what the pinned inputs and
  hardware/ give (atlas-external's and atlas-cli's tests/store.rs). Each goes red after a change of
  the code that writes it until orbdata is regenerated, which is why none is in `cargo xtask test`:
  main stays green meanwhile.
- **The kernel summary** (ATL-88, `include/<tree>/kernel-interfaces.json` and its four CSVs,
  docs/kernel-summary-schema.md) is generated with the headers, from each platform's newest
  root and its names/. Its stage 3 tables join the kernel records' `calls`, `syscalls` and
  `strings`, which atlas-measure's `kernel::sites` reads with atlas-probe's `values::paths` (every
  path from a function's entry to a site) and `values::held` (what each register and frame slot
  holds along one) and atlas-image's `strings` (the one reader of an image's strings). The parity rule therefore covers it: generated from the reference twice,
  it gives the same bytes. Its content is held over synthetic documents, and over HEAD only to
  a rule: every number and command a library file names is listed, under its function.
- **orbabi's freshness is orbabi's**, not a test of orbatlas's: when orbabi is regenerated from
  orbdata's HEAD, `atlas-cli generate --check`, `manuals --check`, `libc-report --check` and
  `site --check`, each `--out` pointed at orbabi's tree (`site` with `--include`), say whether its
  committed outputs are what that HEAD generates.
- **orbdata's gate**, not orbatlas's: that the data reproduces from the store with the pinned
  orbatlas.

## Order of work

The order the work was done in; every step is done.

1. **The front end first, on atlas-fake.** ps4-abi's serve front end is the specification: the
   canvas boards and its features. It gets the overhaul above. The recordings come from ps4-abi's
   abi-serve fixtures, translated to atlas-api's types.
2. atlas-api settles as the front end needs it.
3. The domain crates move over from ps4-abi, cleaned up and split, each with its tests, behind
   atlas-app. The recordings are then regenerated from atlas-app: `cargo xtask record` asks
   atlas-app over the synthetic project of `atlas_app::tiny` (ATL-5.10b, decision-6).
4. orbdata and orbabi are split out of ps4-abi (git filter-repo). ps4-abi is archived.

## Model batches (ATL-107.5)

`atlas_app::model_batch::Batch` is the coordinator the later describe loop calls after accepted
edits for one function, before editing the next. `Batch::create` makes a new orbdata branch and
worktree from the configured base branch, without switching or committing in the source checkout.
The caller opens an `App` in `Batch::worktree()` with its usual store and tools. `accepted` saves
through `Edit::Save`, runs `ReviewChanges`, and commits through the same ATL-72 gate as `Job::Commit`,
with the configured model name and email as author for that job only. The repository's committer,
configuration and hooks still apply. The coordinator grants no edit authority and refuses changes
to ready; submit_function's editing and provenance gate belongs to ATL-107.4.

Before Save, the coordinator captures the exact edited names/ and annotations/ paths.
Save's other journalled writes (including ATL-36's FreeBSD transposition refresh) are
kept for ReviewChanges and the ordinary commit gate, so generation checks retain
their complete saved context. Once that gate passes, those writes are restored to
HEAD and only the captured files are passed to the commit job. `Batch::excluded_files`
names the restored changes for the CLI acceptance report; a clean save has none.
The same journal verification protects later owner edits
and interruption recovery while restoring these generated changes.

The queue tells `accepted` when the library ends. That or `functions_per_batch` (default 50,
nonzero) ends the batch, publishes its current commit through the injectable `Publisher`, then
calls `PullRequests::create`. `GitPublisher` publishes to an explicitly configured remote without
forcing. `GhPullRequests` runs `gh pr create` in the orbdata worktree with explicit head and base
branches. Tests publish only to temporary local bare repositories and use a recording PR fake,
never GitHub; the fake verifies that the remote already holds the batch's current commit.
A failed publication or PR request leaves the commit and count kept: call `open_pull_request` to
retry, without resubmitting the function. A successful request is kept so retries do not open
another PR. Corrections to functions already submitted use the same handle, worktree and branch,
adding and publishing commits to the existing PR without counting a function twice. Publication
of a correction can be retried through `open_pull_request` too.

The per-function guard resolves changed locals and internal functions from the structured
annotation entries on both sides of the diff, using the file's platform and firmware and the
function address. It refuses another function's edits and unresolved ownership, even where the
review has no reference-image jump-to-C identity.

Each model save and commit has a write-ahead journal in its worktree's Git metadata.
Names, annotations, generated FreeBSD pages and pruned files are recorded before writing.
Failure restores only those files and their index entries to HEAD; an interrupted save
can be recovered by `model_batch::prepare_worktree` before opening an App. Recovery keeps
a completed commit and refuses unknown working-tree or index changes without discarding
them. A failed App must be reopened before further edits: the describe loop reports the
function's persistence failure and stops. Publication happens after the transaction and
retains its complete commit on failure.

After a batch ends, new functions require a new batch. Handles live for the describe-loop process; restarting/resuming a run is outside this API.

## Reading completeness (ATL-107.2)

`Atlas::reading` computes the reading of a function's current C in atlas-app, including internal
functions. It lists locals and parameters, internal callees (including function addresses passed
as values), globals, and an internal function's own name, prototype and description. Each item
keeps its missing choices and the explicit reason, if any, from annotations/ `reading_open`.
Which variable of the C a saved `variable:` reason is of is said in one place,
`api/reading_follow.rs` (atl-107.77): by groups of one type and first use, never by the name. Every
reader asks it, and the review pairs its two files by the same groups.
Decompiler spellings use the same recognizer as the site's leak check
(`atlas_choices::published::shapes`), rather than a second regular expression. Missing C is a refusal, never an empty complete reading.

Parameter names are settled by backed names/ choices or an annotations/ prototype. For a
libc-declared export, a parameter bearing its libc declaration's name is also settled: reading
uses the `Prototype::Libc` retained in `Code::function_at`, the exact declaration sent to the
decompiler, and states its prototype, tree and page in the reading label. The decompiler's
names/ precedence applies, so a names/ parameter wins. No second libc lookup is made. A missing
or disagreeing libc declaration settles nothing; local variables and internal functions gain no
names from it. MCP `function_steps` and describe consume this same `Atlas::reading` answer.

decomp attaches a prototype by name, so each function with code is written under a name of its own
(`ghidra_facts::distinct_names`, atl-107.56): a module can export one NID at two addresses, from
two of its libraries. The one measured/ describes keeps the name and takes the names/ prototype.
The other goes by another NID exported there, if it has one, and is told, named and followed by
that; else it is `<name>_<address>`, is told nothing, and is not followed to the first. An image
opened by its own export table (one nothing measures, or one named) opens a NID at its lowest
address, and a call of a higher one is not followed. A function exported under several names takes
the prototype names/ gives any of them. The first library that declares a function decides, the
image's own before those it imports from: another library's names/ describes its own function.
What of a person's prototype decomp is still not told (`Facts::unsent`: all of it, or a type it
does not know, the return's too) is a comment of the C, beside the one that says whose the
prototype is, and the reading's labels of the parameters it concerns say it too.

decomp ends a jump table by the compare that guards it, and where it does not match that compare
with the index (a byte widened, then compared, then scaled) it reads on into the next function's
table (atl-107.76). A function is touched only where its reading is seen to be wrong: it holds code
from outside the function, or an address that begins no instruction of it, or decomp refuses it.
decomp's own warnings over a table are no such sign, and a function read right is sent nothing. A
wrong one is tried without decomp's rule `subzext`, for that function alone, by which decomp
matches the compare itself; if that leaves something wrong, or shows less of the function, with the
entries of its tables as `atlas_decomp::tables` reads them from the instructions (`override
jumptable`), and the C says what they rest on. Every value of a table must go where its entry does:
decomp follows a told table only until it has met each address of it, so where the last entries
repeat earlier ones it is told the first new address of the words after the table too, and the C
names that case as none of the table's; where those words hold none, the first reading stays and
the C says from which case on it is over-read. What shows most of the function is taken, of two
alike what leaves the least wrong; the first reading stays where nothing leaves less. An unsigned
compare of the index ends a table; a mask or a shift only bounds it, and the lowest of them counts.
No entry is shown past the first that leads to no instruction of the function, nor out of its next
table, and the C then says that the end is not known. Where no table is read the jump is shown as a
call; a table of other functions is a call through it. The C says too when it no longer shows some
of the function's own instructions, those its branches and tables lead to. A part nothing in the
image calls, points at or jumps into but this function is the function's (a cold part) where an
entry of its table leads there, or where a jump of it is not read. No table is read when an image
is opened: what is read of a function is read when it is first needed, and is kept with the image.

The assembly of an export ends, by the image alone, at the first `ret` or jump that no conditional
branch leads past. A table's cases can lie after that, where the block for every other value comes
before them. So where one of the function's tables is read, by the same `atlas_decomp::tables` and
the same bound, the listing goes on to the end `.eh_frame` gives the function (`Tables::listed`,
atl-107.86). That is the extent a source is verified in (`Evidence::listed`), so a listed case can be
cited, and no other function's code is listed. The listing says at the jump where a table's end is not
known, how many of its words lead out of the function listed, and where the jump is not read. Where the
image gives the function no end no table is read, because nothing would be added, and the jump says that.
Some modules keep a table in `.text`, behind the cases. No byte of a table that is read is an instruction:
`Tables::data` gives the tables in a range, and a listing of an export or of a range and the check of a
source (`Decoded::code`) leave their bytes out and go on behind them. One line of the listing says what
lies there. Behind a table whose end is not known they go on where the function is known to lead.
A jump through a pointer loaded from memory is no table and gets no note. A listing of such a function
that stops before its end, where a jump is not read or at the 4000 instructions a listing holds, says
so in its last line. The measurement, `Image::decode` and what they find are as
before; so are the readers that take an export's instructions from it (the stack protector, the call
effects and the syscall numbers decomp is told).

A function that ends in a jump to an import is shown as a call of it and a return, whatever the size
of the image (atl-107.80, `atlas_decomp::tail_imports`). The import's stub jumps to an address past
the image, and decomp takes such a jump for a call only where it is longer than 0xffff bytes: in an
image of less than about 64 KiB it went on reading there and refused the function. (Where the slots
of the stubs are writable, as on PS5, it reads a call through the slot, and that stays.) In the bytes
decomp is given, and nowhere else, the jump of such a stub is a call of the import and a return, by
the import's name and prototype. The function itself then returns nothing in the C where nothing but
the import gives a value. That is not known to be so, so a caller's C is not read over it, and says
of it what it said before.

`Reading::complete` requires every item to be settled. `Reading::may_submit` is the common gate
for a person or a model: every remaining open item must carry a nonempty explicit reason. A
reason leaves `Reading::open` unchanged. The GUI draws this answer beside the export steps,
through the revision cache, and uses `Edit::ReadingOpen` through the same command path as models.

A cross-platform take (ATL-107.13) keeps values and portable evidence, dropping every
image-bound source through the evidence gate's shared `reading::source_image` classifier.
It covers reading, model-reading, call-site (including caller corpora), sony-string, sony-name
and sony-constant; a FreeBSD file/line is not an image address. `take::offer` computes the entry,
structures and open reading rows for both directions, used by `other_sides`, `Take` and
`TakeThere`. Missing evidence is projected from the current choices by the checker's own
required-parts and additional-layout-binding rules, so an edit dropping `from` cannot hide
remaining open rows. Supplying evidence settles its row. An offer runs this check, which reads
the function's C on the platform written to, only once the entry it starts from is marked ready
(atl-107.68, `TakeCheck`): it runs after every edit, and took most of the steps' wait. Until then
the offer's reading is `TakeReading::NotChecked`, and where the C could not be read there
`Unread`, both apart from `Checked` with nothing open in the type, its JSON and the words of the
card and the take. The words name the platform read on and the one whose entry is to be ready.
An offer not checked does not open the other platform's names file either: one that does not open
refuses the take, not the sides. A take runs the check always, and again over the state it
writes. The GUI offer, confirmation and
reading, and CLI function_steps, share atlas-api's vocabulary. A take stays one revision and
one Undo; a send with open evidence never carries ready.

## Function review decisions (ATL-107.6)

`Atlas::review_functions` answers a pull request's functions and their decisions; `mark_review`
keeps one decision. A function is identified by its platform, firmware and `FunctionId`, and its
mark by the pull request and the last commit that changed that function. The existing entry
reader reads each commit as well as the batch diff, so another function's commit in the same file
does not reset an OK. Model batch commit subjects identify the submitted function, including its
changes to globals and internal callees; their `Platform`, `Firmware` and optional `Image` fields
record the submitted identity. An absent `Image` retains the legacy base-image rule. Review consumes that image instead of the reference identity of a names entry.
That entry ownership carries into ordinary correction commits too. Ownership is a set: a commit
that changes or removes an owned entry advances every previous owner's head, whoever the commit
submits; the submitted function advances too. Model commits and ordinary corrections use the same
head-advance function. Earlier decisions remain only in history at the new head. Ownership retains the format key
used to compare each entry, separately from its displayed subject: annotations use the image
and address, locals their function and storage (including stack ranges), reading-open reasons
their function and item, names labels their address, and objects their NID and library.
Renaming any of these preserves the submitting function's ownership, and a variable's reason that
is saved under the variable's new name hands its owners to that key. Structures are types at
no address. Their required persistent `id` (ATL-107.15) names a logical structure in one
file, shared by every default, firmware and SDK variant. Version copies and repeated takes
keep the source ID. Ownership uses that logical ID; comparison distinguishes applicability
within it. A rename or layout change retains the ID. Ordinary readers, full checks and
partial/save checks refuse a missing ID, naming the entry and asking the owner to run
`atlas-cli migrate-structure-ids <file>`. Only that explicit migration command accepts
legacy no-ID input, allocating deterministically from the original ordered document.
Comparison, ownership, submission and captured references require explicit IDs and never
fall back to the structure name. An ID replacement retains `previous_ids` before replacing
the payload, so every owner follows the replacement. Without that explicit association,
a different ID does not inherit the old owners.
The shared ID asserts identity across disjoint applicability without requiring a shared name
or layout. Check refuses malformed IDs and same-ID entries with identical or overlapping
explicit applicability; the default remains the fallback outside its variants.
`structure_id::record_transition` is the one writer for ID replacement, retaining all prior
transitions. Equal-ID retakes are idempotent; migration adds only the ID.
A take's retained firmware and
SDK variants receive that same ID through metadata updates stored in the offer, without
changing their choices or applicability. `structure_id::associations`
calculates entry associations from each original ordered document pair. Review records
its comparison and ownership maps together once per file transaction, then transfers
all owners before advancing heads; returned decisions remain in each owner's history.
A remaining disjoint variant keeps its owners too. Cross-platform take and TakeThere
share the offer's recorded result for preview, comparison and application.
Public renames resolve references before editing and rewrite C identifier tokens in names
and the applicable annotations documents as one transaction, respecting firmware, SDK and
image-local declarations. Resolution uses the complete, unprojected catalog of all images
and firmware, retained through image-edit scopes, and the shared annotation file-key resolver.
Owner SDK arms are split at every structure-variant boundary; differing destinations refuse
the rename atomically. Before publication, rewritten references must still resolve to the
renamed entry in their scope; destination references must retain their original resolution.
Public and image-local renames share `type_rename::validate`: project each firmware and SDK
interval covered by the file, resolve every reference (including projected defaults), and refuse
collisions or capture before publishing. Annotation references are read in their owner SDK arms.
Refusals retain the original documents, dirty state and revision with a reason.
Every type-respelling path uses the shared tokenizer.

The configured review cache holds a `session.json` per project, beside the fetched reviews. It
keeps the decisions and the current function heads of reviewed pull requests. A changed function
is unread while earlier decisions and return comments remain in its history. Returning requires
a nonempty comment. `atlas_app::review::returned(project)` is the describe queue's one reader of
returned functions and their comments. Reopening a review refreshes its current function heads;
a mark refuses if the pull request changed since the reviewer read it.
A pull request that cannot be read (its service away, its base branch gone) stops no other: its
returns stay in the queue as last known, and `NextFunction::unread_pull_requests` says which and
why. MCP and the describe run's report carry it.
The returned queue fetches only reviews with current return decisions and ignores deleted local
review references, so a finished historical review cannot block a live return.

`Atlas::pull_requests` lists every open request of the project's orbdata origin and reads its
functions through that same fetched-tree and entry path. `PullRequests` is the single replaceable
service boundary for creation, listing and merging; the gh adapter names origin explicitly and
requests all pages. `App::with_pull_requests` supplies the synthetic service in tests and in the
review recording, where local branches stand in for hosted requests. The Review queue opens a
listed request through the existing Review job.
Opening Review and its Refresh pull requests action re-ask that API list, including at the same
local revision: publication, correction and closure can happen outside the GUI.

A pull request reviewed by its number is compared with the branch it merges into, which its
service names (`PullRequests::base`, `PullRequestHead::base`), never with what the project has
checked out; a branch, a commit or a clone is compared with the project's HEAD. `Review::against`
says which, and `Verdict::Nothing` why there is nothing to review (atl-107.64). Only the base and
the head are laid out. `review::git::history` reads the commits between them from git's objects:
the files a commit changes as blobs, its measured/ from whichever side has the same tree. For a
commit whose measured/ neither side has, the tree is made beside the sides, each file the base has
too a link to it, two at most, and removed at the end. Nothing of the cache is opened to be written
again: every file is a new one, so none is written through a link. A path that is one name on this
disk with another of its tree (`PS4` and `ps4`) is not written, and the files check fails on it. A
tree that a process left behind when it ended is removed when its lock is free. `entries::Reader` reads every commit and keeps what it
resolved of a measured/ by that tree's name. `history_tests` holds the result to the history read
from a tree laid out per commit. `mark_review` fetches the head alone; the list and the
returned queue keep each pull request's functions while its base, its head and the store's files
stay the same, and apply the marks to them. A merge needs the branch and the merge base that were
reviewed as well as the head; a branch that only went on has the same merge base, and whether the
change still applies there is the service's to say. An asking of `gh` ends after 60 seconds, or
with the review's Cancel.
`Atlas::review_call_sites` answers who calls a reviewed function from the review's own head, opened
on the function's platform and firmware.

Every changed names function stays in the review list, including an entry absent from the
measurements. Its detail reports that C was not found in its image; resolving no function must
never discard a contradictory entry.
`review_function_detail` opens one listed function through `review::sides::Open`, including a function
whose image the original entry row could not navigate to. Names choices keep each field and its
sources; annotations fold under the submitted function and open as its C before and after.
`review::lines::c_rows` is the C alignment shared with `code_comparison`; the unified review C is
made from those rows too. Identical bodies bypass alignment; common normalized ends are trimmed,
and the remaining LCS table is capped at 262,144 usize cells (2 MiB of cells on a 64-bit host,
plus row bookkeeping). Larger middles
are displayed as removals followed by additions, retaining both texts; the comparison view says
that this middle is shown as a replacement. Work and memory outside that cap are linear in the
input and output sizes. The UI opens complete after-C by default through `review_function_after`,
using CodeView with the API's identity-bound line references. This query retains the unaligned
before text and the reviewed function's own base name, resolved by its full identity, without
computing a C diff. Only Before and Diff request `review_function_detail`'s c_rows alignment;
the two queries have separate cache entries. Large textual changes are counted and
expandable, without claiming that the alignment classifies semantic changes or re-rendering.
The grouped choice table takes plain view data and returns a selection. The decision bar stays
outside the scrolling function card, and earlier decisions remain under Review history. Its decisions write the review session
store, never names/, annotations/ or ready.
The function card shows current open-item reasons and evidence separately from C. Each choice
shows both sides of its own evidence, including evidence-only replacements, and explicitly says
when a side has none. J/K move between functions,
N selects the next unread function, and O/R use mark_review, with no shortcuts while typing.

Review rows retain their stable NID or `fn_<start>` identity beside the head's chosen name,
with a summary counting changed local, global and structure entries once and flagging name and
prototype changes. The opened review also supplies the unresolved reading/form count; an
unavailable reading leaves it unknown. `ReviewChange::choices` and `ReviewDetail::choices`
project each stored value with its own sources and original source JSON, including model
instruction quotations. Naming warnings reuse the submission gate's policy, including its
personal-name exemption. Measured-shape loss warnings are not projected yet.
Function detail retains current `reading_open` reasons and their evidence, marking whether each
still matches an unresolved item. Reason changes also retain the before and after text and each
side's own evidence, including removed reasons, beside the current reasons. Project caller and
access context is unavailable when the viewer's platform or firmware differs from the reviewed
function; queries otherwise retain its complete function/image identity. The complete `after_c` uses the ordinary `function_c` answer;
choice identifier and evidence line indices refer to that answer, starting at zero. Identifier
matches reuse the code view's resolved token subjects: local storage and the display-selected
stack range, global address,
structure/field identity, function address/NID and parameter position, never identifier spelling.
Token locations retain those resolved identities within each line too, so a field and a local
with the same spelling on one line have separate links and highlights. A field token keeps its
resolved structure/field identity alongside global-address navigation. Evidence matches
instruction addresses in the same image only.
`renamed` indexes the choices whose identifiers changed. No review decompiler path is added.
A completed review clears the GUI's earlier progress and cancellation strips.

`merge_review` re-reads the service's open request and the current per-function heads, and names
every function still unread or returned. It refuses a moved reviewed head, a review with a check that failed or has not ended,
and a review with no functions. Only then does it call `PullRequests::merge` with the exact head;
the gh adapter uses `--match-head-commit`, so a correction racing the service call is refused too.
A service failure leaves the review unmerged and may be retried. Success sets `Review::merged`
and is acceptance; it writes no ready flag. The GUI offers Merge only for the current reviewed
head with every function OK and asks in an AskCard before sending it.

### A review while it is made (atl-107.65)

Once a review job has read a pull request's entries its watch says `JobWatch::listed`, and
`Atlas::open_review` opens it in the session: its functions are listed and opened while the checks
run. What is not known yet is a state of the types, never an empty list or a zero: `Review::pending`
names the checks not ended, `Verdict::Checking` is no verdict, `Verdict::Unfinished` says why there
never will be one, `Review::readings_pending` and `ReviewFunction::open_items_pending` say the
readings and the open items are still to come. The answer changes at the same revision while
anything is pending, so the front end asks it again until nothing is. A mark given meanwhile counts;
a merge is refused before every check has ended. The working tree's review opens when its job ends,
as before.

What was given up is said too. `Review::readings_unread` says why some open items never came
(Cancel, a head that moved, a reading that failed: one decomp timed out in, or an error of
orbatlas's own), so none is never said of a function not read; a verdict given before a Cancel
stays, since every check had ended. `ReviewDetail::c_unread` names the sides whose C decomp failed
to read: nothing is compared with it, no line is said to be gone or new, and it is read again when
the function is opened again. A job that panics ends as failed with the panic's words, and a review
it had listed ends `Unfinished`; a panic of the thread ahead leaves the function to the reader, one
in what the person opens is said and read again when it is opened again, and one in a function's
open items leaves them unread.

`review::live::Live` holds the review and the two threads beside the job's: the reader answers what
the person opens, the last opened first; the one ahead reads the next unread function (as Next
unread goes), then each function's name and open items, which the job waits for. Each opens sides of
its own (`review::sides::Open`) and keeps them between functions, so neither waits for the other.
`Atlas::review_ready` says whether a query would be answered at once, and has it read where not: the
window's worker asks that, answers `Loading` and goes on to its other queries, and never waits for a
function.

What is read once: a pull request's entries, by the list and the review (`pulls::Kept`); each
version of a file of names/ and annotations/ in the history, and the scopes and identities of its
entries (`entries::Reader`); a function's C on each side, whichever thread reads it
(`code::SharedC`); an annotation file's typed reading, until the document is changed
(`annotations::Doc`).

What is held: a thread keeps the sides of the two versions (platform and firmware) asked last; 64
opened functions are kept, the one asked least recently let go of first; the checks open one side on
one platform at a time over a review cache (`review::turns`), and none is left before measured/ is
measured again. So up to eight sides of the two threads and one of the checks are open at once. A
side has no limit of its own (its measurements, its images open in decomp, their cross-references),
and the C shared between the threads grows with the functions read. The checks do not use the
threads' sides: they read the review's own platform at its reference firmware, a thread each
function's version, and an `App` belongs to one thread. Everything goes when another review is
opened or the project closes. Cancel, another review, a head that moved (found by the list or by a
mark) and a closed project end the checks and the reading ahead (`Live::stop`); a review already
open stays readable, with no verdict.

The list of pull requests holds nothing up either. The window asks `Atlas::pull_requests_known`,
which answers what is known now: `Loading` until the host has named them, then each one's number,
title and branches with `functions_pending` until its history is read, or why it could not be
(`unread`). `review::listing::Listing` asks the host and reads the histories on a thread of its own,
one pull request at a time, only while the list is asked for and no review is being made; a review
that starts has it give up the history it is reading. What the review read comes first, since it
costs nothing. Of the host's service the list is the last served: it is stopped for any other asking
and asks again (`review::Service`). A pull request read at the head and branch it still has is not
fetched again after a mark; a refresh, a merge and a store that changed have each read again. The
entries of the pull request read last alone are held; of the others only their functions.
`Atlas::pull_requests` is the same list waited for whole.

One fetch of the review cache's repository runs at a time, with the sides it writes out
(`git::alone`, by `review::turns`). The list's gives way: it ends once anything else of this process
waits for the repository, and is made again after. A fetch ends when git has said nothing for 2
minutes (its progress is asked for, so this holds over http and ssh), or when its review is stopped,
never for its length: git would begin again from the start. ssh is run as the person has configured
it, in batch mode, so it asks nothing. A mark needs none of it: the head is asked of the remote by
name (`git::head`, `git ls-remote`, 5 seconds at most) and nothing is fetched. Where the remote does
not answer the mark is refused, and says that nothing was recorded. A host that names a head the
reviewed one was made from is behind, and the review goes on; one put back to such a commit is found
by the next mark or merge.

Every program is started through `atlas_external::program`, one at a time in the process. macOS makes
a pipe and marks it as not inherited in two steps, so a decomp the thread ahead started between them
kept the end of another program's output, and the checks waited for that output for ever.

A merge still waits, and the window with it: for the service to name the open pull requests and the
branch, and to merge (a minute at most each); for a fetch of a review that has the repository; for
its own fetch; and for the history of the pull request where the head moved since it was read. The
last three take 10 minutes at most together, and then nothing is merged. It does not wait for the
list.

The returned tuple carries `ReviewFunctionId`, retaining the platform and firmware. The describe
loop asks `returned` of the source project whose review session the owner uses, before opening a
model's separate batch worktree. A model correction invalidates the return at its new function
head; the comment remains in review history.

Review opens its primary sides on a platform measured on both sides (PS4 where present, otherwise
PS5), independently of the viewer's selection. Each owned function detail opens its exact
platform and firmware; the function rows and material name that image. A PS5-only project needs
no PS4 measurement to review its batch.

## Describe queue (ATL-107.3)

`Atlas::next_function` asks atlas-app for the next group in one library or a set of libraries.
MCP exposes the same query as `next_function`, with `library`, `libraries`, an ordered `set`,
or ordered `functions`. `Atlas::next_function_selected` shares target selection between MCP and
describe's first pass. Sets use the existing set reader and resolve to the selected session's
full identities in entry order. Targeted graphs contain only the targets' transitive callees
within project libraries. SCC dependencies precede callers even across export boundaries;
non-target components precede targets where possible, then target order and address break ties.
Shared callees appear once. Missing set exports are unavailable items, not fatal selection errors.
Ordinary targeted work comes from the selected session's targets and transitive callees.
Other contexts contribute only their own in-scope returns and those returns' dependency
closures, including whole SCCs; unrelated returns never introduce target copies there.
Selected targets and surviving returned roots use the same dependency discovery over all
project libraries, each at its own exact platform and firmware.
The original library queries retain their whole-library ordering. The source App reads `review::returned` first, preserving each return's
pull request, full platform/firmware function identity and owner comment, even for complete readings.
Each return is validated on its recorded platform and firmware independently of the viewer's
selection. Components containing returns come first, retaining every member and each member's
own pull requests and comments. Submission eligibility skips whole components, never individual members.
Ordinary work uses the image call-site scanner already used by xrefs and the code view's direct
caller counts. Direct calls and tail calls join internal starts and exports; resolved imports in
the requested images join the same graph. Unresolved calls add no guessed dependency.
Every export retains its library and the image its measurement names. `code::function_images`
builds the single scan set for the queue and internal lists: the base, every `other_images` record,
typed function and structure owners (`only_in`), and the images named by returned or unavailable
queue entries. Images with only shared public exports still contribute internal starts. The queue
resolves `only_in` through the same record-image rule as header evidence. An export present in several binaries is queued only from
its recorded image; shared exports in other binaries remain graph vertices for ordering. Foreign exports remain graph vertices for ordering but never become functions
of the requested library; requested libraries of one image share address vertices.
Caller evidence, including `caller_relocations.images[].image`, names foreign callers and
never adds a library image to that set. Unreadable typed measurements report their error.
Alternate-image exports and internal starts have answerable identities. `Code::function_graphs`
resolves each owned export and internal start through `code::resolve_identity`, using one opened
binary, the complete selected firmware measurement and its image view, and retains the returned
`FunctionId` beside its vertex.
The scheduler consumes those IDs without reconstructing them from NIDs or addresses. Vertex keys
include the image name, path and digest, so identical bytes in different images remain distinct.
Import edges use the recorded export owner within the same platform and firmware; ambiguous
foreign targets add no guessed edge.

Graph scans retain each readable image and record image-level failures even when that image
has no owned exports whose identities could carry the failure. The queue retains these in
`NextFunction::unavailable_images`; MCP never calls such an answer ordinary exhaustion.
Describe retains these diagnostics in its report independently of function limits or set filters.
Its documentation queue also preserves all readable public rows and reports unavailable code
per function, along with the list's image diagnostics.

An unavailable binary or unreadable C contributes its concrete reason to
`NextFunction::not_answerable`, retaining the full function identity and any pull requests and
owner comments. This applies to ordinary work as well as returns and cannot block exhaustion.
The queue checks reading availability when it considers a component, once per member, before
consulting submission eligibility. Returned components use workbenches opened at their recorded
platform and firmware, including unreturned members; the viewer's measurement is never substituted.

Strongly connected components stay together. Internal components come first, sink levels before
callers; components containing exports come last with the same ordering. Within a level, the lowest
address wins, with the full image identity breaking ties. A mixed internal/export cycle remains one
export component. The queue skips a component when every member's `Atlas::reading` satisfies
`Reading::may_submit`, the submission gate's own rule: all items are settled or every open item
has a nonblank reason. Its callers can then advance. Only an owner review return with a comment
brings that work back first. Library, set and functions selectors, MCP and describe share this
rule; missing C cannot prove submission eligibility.
Queue answers count identities in the same scheduling pass without reading C past the next
group. `counts.pending_candidates` is an upper bound on unreturned pending work: later
candidates have not yet been proved eligible or unavailable. `counts.pending` is exact when
all unreturned candidates have been considered, otherwise null. `counts.returned` counts
returned identities once, including unavailable returns. `counts.total` counts enumerated
identities, including settled and unavailable functions, without guessing missing image sizes.
Counts include the answered group and follow the same selection and attempted-identity cursor;
unavailable diagnostics remain included independently of that cursor.
An empty answer without unavailable items is ordinary exhaustion (MCP says `nothing left`), while an unknown library refuses.
The query changes no choices or ready flags. Fake queue answers are recorded by `cargo xtask record`
and invalidated after edits, so a fake never implements its own scheduler or shows stale work.
Every answerable item carries `CallerSummary`, the first three sites per source from
`CallSites::caller_summary`, with source totals and measured run records. Describe uses the same
projection. Indexed and image-scanned caller names share `xrefs::caller_name`: exports keep the
GUI's names/ or existing known name, else their NID; internals use image-bound annotations/
labels, else `fn_<start>`. Export NIDs are also retained separately.
Caller-evidence failures remain explicit summary problems, independently of queue availability.
Caller summaries use reading's same current or retained version context, preserving unsaved choices
on the viewer's platform and firmware.

`function_steps` projects `Atlas::steps` and `Atlas::reading` at one revision using that shared
vocabulary, with the GUI's default selection and no personal skips or jumps. Internal functions
have only reading items, since they have no public names/ steps. Unknown functions refuse.

## Function submission gate (ATL-107.4, slice 1)

`Atlas::submit_function` takes a revision, one `FunctionId` in its identified image, the model's id and one
nonempty `Edit::Batch`. atlas-app trials the ordinary edit requests, checks the resulting form
steps and `Atlas::reading`, then restores the trial, including its decompiler and progress caches.
Acceptance adopts that exact validated trial snapshot: one revision and one Undo, without
resolving layout keys or function identities a second time. The gate
saves and commits nothing; the describe coordinator owns commits.

`submit/edits.rs` applies the batch's edits to the trial in stages (atl-107.69): everything that is
not a choice of a local, the values of merged variables with the splits of the same values, the
other choices of locals, and last the `variable:` reasons, whose keys and fingerprints are the
final C's. The choices of locals go by storage, because the C declares locals in an order that
follows the one they were chosen in. A refused edit waits and is tried again on the C the others
give, until a whole pass applies none; only its last refusal is reported. Of the edits of one
choice the last one listed holds: an edit is not tried while one listed before it of the same
choice waits.

An edit that renames or deletes a structure waits likewise for each edit listed before it that
gives a type naming the structure, and an edit listed after a rename whose type names the old or
the new name waits for the rename. An `ImageStructure` and a change of size hold no type back.
`submit/choice.rs` says what each kind of edit writes and which types it gives, in one exhaustive
match, and is the only definition of both relations. A name for a measured layout or for a laid
global renames a structure the edit does not name: what it renamed is read from the trial once it
is applied, and it is taken back and waits if such a type still does. `submit/types.rs` then checks
the result, whatever the order was: a type may not name a structure the batch took away, nor may a
type the batch gives name an `SceXxx` that this library's files do not declare (a structure, a
constant set) and decomp is not told. A structure of another library's files does not count, and a
name that was undeclared before the batch is left alone.

A set of constants is of a library and its entry names no function, so `submit/constants.rs`
holds it to the submitted function by its uses (atl-107.88). The kind of edit is decided before the
batch is tried: only a set made whole for the return or a parameter of that function, and values.
The rest is decided on the result: what in names/ and in the annotations of every image of the
library uses the set, and whether each value the batch brings is read in the function or in one it
calls directly. A value may be read in data as well (`ReadingAbout::DataReferredTo`): only at an
address that a rip-relative operand of one of those functions has, and only as the bytes that
the file has there. `check` knows no function for a set's value and takes any mapped data, so
the gate is the narrower of the two.

A new set is a type of its name wherever that name is spelled. `submit/taken.rs` therefore refuses a
name that anything but the submitted function had as a type before the batch, in names/ and in the
annotations of every image of the library, on each platform the project holds. A platform whose own
names file has a set of that name is left out, because its types mean that set. The same file refuses
a new set, value or structure of the image that takes a name the library's header or C has already.

What callers pass an argument is a register, and `atlas_choices::constant_sets::read` alone says which
number it is: as the base of the set reads it, else as the parameter's type or the base proposed
does. The steps, the gate, the Constants workspace and the family panel take its numbers, and the C
reads a constant by the same `Integer`.

When nothing applies any more the batch is refused; the first of a pair that waits is then given
up, and the later one is tried for its own refusal. A reason for an open step keeps its listed
place: it is refused after an edit that does the step and taken before one. A batch costs at most
one decompilation for the C before its first edit and one for each edit that changes the C, as in
the listed order: a second try reads a C the next edit or the checks read too.

Every saved source of the function's names and annotations files is held to the image again at each
submission, and again at each save (atl-107.63): a name in one entry is quoted by another's source,
and a file can change under the session, so no verdict is kept. What makes this cheap is
that a source costs its own instruction and not the library. `reading::Evidence` finds the
instruction with `listing::Decoded`, a listing's instructions by the image alone, and writes that
one instruction's text with the names; `code::Quoted` holds the names of an image for one check,
made from the documents that check is given and dropped with it.

`Atlas::preview_submit_function` runs this same gate inside the GUI's pending-edit
transaction and returns its refusal, rendered model C and steps/reading from the
trial. It restores choices, reader and view caches on every result, never adopts
history or bumps the revision. MCP exposes it as `submit_function` with optional
`dry_run: true`, also without `--rw`. The preview renders the C already read by the
gate. Describe keeps a passing dry run in the tool conversation until a real submit.

Submission reads its function's references and imported annotation context before taking its
baseline. Differences compare document contents; a document registered later is compared with
its saved contents (or its initial empty document), so loading alone grants no edit and creates
no change. Actual edits outside the submitted function still refuse.

Refusals distinguish request failures (including stale revisions and missing function/image identities)
from a list of items. Each item retains a step kind and position, reading key, choice key or
nested edit path, the GUI's shared words, and its reason. Refused sources retain their source too.
Every explicit model source must name the submitted model; the existing workbench evidence check
holds it to its image, instruction start, function scope and quotation. Model evidence must
lie in the described function or a direct callee, except that decoded instruction starts
outside every measured function and export listing in that image are also accepted (shared
tails). A direct callee is a function whose start the described function's code calls or jumps
to, on a condition or not (ATL-107.66): `reading::Evidence` holds those edges once, for this
check, an image's own call sites and the queue's order. A jump inside the function or into the
middle of another gives none. An image's direct-call counts (the summary card, the internal
functions' list and the Name dialog) are taken from the same edges. These still use atlas-image's
own scan, which `measured/` rests on, and can miss a conditional tail caller: the callers list of
an export of a base image and MCP `xrefs` of one (the index of atlas-measure's `xrefs`), the
"site(s) of the image call it" note of the listing and of a jump's destination, and the summary's
"calls it" entries, which read call instructions alone. Other functions retain the `reading-outside-function` refusal. A model cannot
change ready through direct, nested or copied entries.

For public return, arity and parameter name/type choices only (ATL-107.47), a whole function
measured as one indirect `jmp` through an import or relocation slot may use an instruction in a
caller image on the same platform and firmware. A proven function extent must end exactly at the
jump's next instruction address; missing bounds, register operands and ordinary memory refuse.
`reading::signature_caller` is shared by the editor and persisted-source check. The existing
identity/digest image cache retains the thunk proof, source measurement resolution and import-bound
caller index. Evidence and the function graph share one call-site scan per opened image; each
persisted-source check and Save preflight shares that cache across all its sources. The cited function must call that export; a name or an
image-wide import grants nothing. Instruction alignment and model quotation still use the
ordinary evidence verifier in the caller image. A second kind of function passes the same rule for
the name and the type of a parameter (atl-107.92): `reading::passed` follows every way through its
code and holds where the parameter's register reaches a system call, or a stub that makes one,
before anything reads or changes it, and where nothing reads it after that: not through r10, not in
the rest of the stub, not in a function that finds it there. A target without an entry in the image's
list of functions is read from its address on, by the same rules. Its caller may be an image that nothing
measures, found as `reading::field` finds one, and the cited instruction is then the call itself. Without a store
neither side is known, and the source is not verified. Other entries retain the same image-mismatch
refusal. Published source formatting retains the caller image for headers, manuals and site.

Open form steps and unsourced choices block; steps waiting for a measurement or console run do
not. `Edit::ReadingOpen` keeps explicit reasons in the existing annotations record. Reading items
use their reading key; form steps use `atlas_api::words::step_key` (`step:<kind>` or
`step:<kind>:<position>`, positions counted from zero). A reason permits an open item without
settling it: reading rows remain open and form steps keep their state, displaying the reason in
their notes. A reason never excuses an unsourced choice. atlas-fake replays recorded gate answers
from a fresh session and uses its ordinary batch history for acceptance; it refuses an unrecorded
submission or a submission in an edited session.

## Describe runs (ATL-107.9)

`atlas-cli describe <library|set>` coordinates the existing queue, typed prompt and
batch conversion, `Atlas::submit_function`, and `model_batch::Batch::accepted_with_run`.
`Atlas::next_function_after` uses the same queue with run-local attempted identities
removed after recursion-group prioritization. This cursor changes no choices,
readings, or review decisions; refusals and accepted but still open readings cannot
block the rest of a run. atlas-fake replays recorded cursor queries, never schedules.
The source App owns review returns; each model App opens in its new data worktree.

Each function builds a fresh message list with the fixed prefix. Context includes the
reading and stable step keys; optional sourced `open_items` become ordinary
`Edit::ReadingOpen` edits. Submission refusals retain their structured issues and
per-response usage in the run report. Within this function's conversation, the exact
assistant answer is followed by a user message containing the serialized gate refusal,
identical to MCP's structured content, including item identities, GUI words, sources
and reasons. A corrected whole answer reuses the ordinary converter and submission
gate. After `--max-refusals N` gate refusals (default 3: an initial submission and two
corrections), the function is reported escalated with its last refusal and no save or
commit, and the next function starts fresh. Provider/answer/conversion failures advance
without retrying. `--escalate-with` starts a new conversation with a separate stable
prefix and the function context last. Native OpenAI-compatible tool messages use the
existing ureq OpenRouter transport. The in-process MCP server supplies its read-only
tools plus submit_function, dispatches them with its ordinary --rw permission check,
and returns structured results with the original tool-call ids. The coordinator
defers the interactive tool's save to the same Batch::accepted transaction as typed
answers; no second submission or persistence path exists. Escalation has independent
limits: --max-tool-calls defaults to 16 individual calls and --escalation-max-refusals
to 3 tool refusals. Hitting either records an escalated failure without saving and
advances. Sessions are keyed by model as well as library/image; each accepted report
entry names its accepting model and its batch uses that model's author identity.
Queue entries marked `not_answerable` are skipped and reported. The report retains the model id,
per-response provider usage, committed acceptances and PRs. `--limit` counts functions.
`Batch::finish` seals a partial batch on exhaustion or a limit, including after a
refused last function; an empty batch publishes nothing. See `docs/describe.md`.

### First-pass documentation deferral (ATL-107.12, part A)

The typed first-pass answer contains names, signatures and annotations, with no
function or parameter documentation, return prose, errors or side effects. The batch
converter emits no documentation edits and uses `description: None` on internal labels.
One recursive batch policy is shared by the typed converter and native tool rung.
It refuses documentation edits, including error names, FreeBSD page matches,
descriptions on labels, copied entries and carried manual sections, and enforces the
exact explicit documentation reason. `docs/describe.md` lists the generator fields audited.
Documentation step kinds are derived from `atlas_api::words::manual_sections`, also used
by the GUI's manual sections, unfolded result sections and choice of manual material.
The ordinary submission gate remains the sole completeness and provenance gate.

The fixed prefixes request sourced `ReadingOpen` reasons of exactly `documentation pass`
for the public doc steps and internal function reading keys. The reasons come from the
answer, never an implicit exception added by the coordinator. A missing reason reaches
the ordinary gate and is refused as an open item; an explicit reason keeps it open and
visible in the existing step notes and review. The second pass is described below.

### Documentation pass (ATL-107.12, part B)

`atlas-cli describe --pass doc <library|set>` reads an archived, committed snapshot
of the source data repository's `main`, independently of its HEAD and working files.
That same commit is the model batches' base; `Batch::create_at` refuses a moved base
before creating a branch. A model branch's first-pass commit is not acceptance.
The default remains `--pass first`; a doc run cannot select an alternative base.

The documentation queue reads public function rows, including complete code readings.
It takes only functions whose name, arity, return and parameter steps are all done
and which have a documentation step open with exactly `documentation pass` in that
snapshot. The shared `words::manual_sections` defines documentation here too.
Other open reasons and completed steps are protected; skips retain identity and reason.
A separate fixed prefix and typed schema carry the accepted declaration and code,
with the existing value-only callee projection. Documentation answers use the same
confidence ladder, ordinary submission gate, refusal messages, tool dispatcher,
journalled transaction, model-run trailer and review path.

Both rungs share the recursive documentation-only batch policy. No declaration,
annotation, structure, constant, whole-entry copy or readiness edit is allowed.
Each selected deferral is explicitly cleared or replaced before the ordinary gate:
a still-open step needs a new sourced reason other than `documentation pass`.
The typed converter clears omitted reasons; tool submissions must include the
corresponding `ReadingOpen` edits. Merging the batch accepts its documentation.

### Describe model ladder (ATL-107.11, slice 1)

The CLI reads an owner-edited JSON `--describe-config` with the default OpenRouter
model id, ordered `escalation_models`, final `tool_model`, confidence threshold and
limits. Flags override settings for one run; `--escalate-with` remains the final
tool-model override. No credential field is accepted. Flag-only runs retain their
previous defaults and optional tool rung. No benchmark or automatic model selection
is involved.

Each typed rung starts a fresh conversation and refusal counter. The minimum over
all answer choices (including nested choices and open-item reasons) is the function
confidence, so a weak choice cannot be hidden in an atomic batch. Below the configured
threshold, the whole answer is discarded before conversion or submission. Equality
passes. At N gate refusals, the next typed model starts; after the typed list, the
existing native MCP tool loop is the final rung. Exhaustion reports the function as
failed without saving choices. Accepted answers retain the producing rung's model in
every ModelReading and use the existing gate and journalled batch transaction.
The report's `functions` records the ordered rungs tried, each model and mode, usage,
confidence/threshold or refusal count/last refusal, and the final tool outcome.
Each accepted function commit also carries one `Atlas-Model-Run-v1` JSON trailer.
`atlas-api::ModelRun` names the choosing model and the earlier rungs in order, with
confidence/threshold decimal strings or refusal counts and short GUI item labels from
the last refusal. It carries no response, usage, credentials or quoted source. The batch
checks that its model agrees with this record before the existing save/commit transaction.
Review reads it from that function's submission commit, independently of the run report,
and returns it through `ReviewFunction::model_run`. Other functions' commits and ordinary
corrections retain that provenance; a new model submission replaces it. Older commits with
only `Model` yield that model and no escalation path. Commit metadata never blocks review of
its changes. Unreadable, repeated, mismatched or invalid metadata retains the model only when
its own field is readable, drops the escalation path and explicitly says the model record could
not be read in the shared GUI words. Damaged function/image metadata falls back to the entry diff
and any readable submission identity; an unreadable model is shown as unknown.
The per-function GUI words these facts through `atlas-api::words::review_model_run`; a function
with no escalation shows only its choosing model. The fake review fixture includes both
confidence and refusal escalations. `cargo xtask record --review` records its API answers;
`cargo xtask record --review-model-snapshot` records the review snapshots, including unreadable
records with known and unknown models, on a GPU host.
