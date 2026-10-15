# orbatlas UI redesign: specification

Status: design approved by the owner on 2026-10-08, screen by screen. Not yet implemented.
Audience: whoever implements it in the orbatlas repository (the owner, or Claude Code working there).

The designs are 27 boards on a design canvas. **They stay outside this repository**: they show
decompiled code of Sony's libraries, which no public repository carries. Each board is a self-contained
HTML file, kept on the owner's machine at `~/src/orbkit-dev/.ui-design/boards/<name>.dc.html`. This
document refers to boards by the names in section 10.

This specification was written without access to the source code. Everything it says about egui is
general; everything it says about the current app comes from screenshots and the owner's notes.
Section 9 lists what must be checked against the code before work starts.

---

## 1. What the redesign is for

orbatlas produces C headers for orbsdk. The owner's main job is naming one function to the end.
The app grew feature by feature, so every panel has the same weight and nothing says which job it
serves. The redesign fixes that with one rule:

> Every screen shows, at all times, **the result** of the work and **the one step** that moves it forward.

Nine problems were recorded before the redesign (`docs/` notes, "what hurts in the UI today").
Each stage in section 8 names the problems it closes.

## 2. Rules every screen follows

1. **One primary path.** Pick an item, read the material, answer the next step, see the result change.
   Evidence, sources and bounds are one level down.
2. **The result is always on screen.** It is the exact text the generator would write now, unsaved
   edits included. A step card shows the difference its answer would make before it is accepted.
3. **One next step.** Exactly one card is the next step. It asks a question in plain words, shows the
   proposal if there is one, and has one primary button bound to Enter.
4. **No dead ends.** A step the tool cannot finish says so and offers ways on (board `NoMeasurement`).
   A step never waits on something that cannot arrive.
5. **A refusal sits next to its cause**, in plain words, with the fix as a button (boards `Refused`,
   `Local`, `FieldMenu`). The status bar is not used for refusals.
6. **Every edit can be undone where it happened.** A confirmation strip with Undo appears above the
   step card after each edit. Unsaved edits are listed, each with its own Undo (board `Saving`).
7. **Where a name goes is always visible.** Two badges, used everywhere:
   solid `goes to the header`, dashed `for reading only`.
8. **Who says so is always visible.** Three source kinds, as words, never as dots alone:
   `measured` (the tool read it from the code), `FreeBSD` (taken from its page or header),
   `you` (the person's own reading).
9. **Nothing is claimed without a source.** The strictness of the domain stays. Where the result
   reaches a header a source is required; where it is a reading aid the default is "code you read"
   (confirmed by the owner).
10. **Plain words on the surface.** Internal terms, decision ids and task ids do not appear in the UI.
    The precise term is one click away where it matters.

## 3. Vocabulary

| Today | Redesign |
|---|---|
| exhausted | your move |
| in progress, untouched | later |
| ready | ready |
| linked, system | not yours |
| contradicts | conflicts |
| floor .. ceiling, arity | argument count ("the code shows at least 2") |
| arg 0, arg 1 | argument 1, argument 2 |
| names/ | goes to the header |
| annotations/, this image only | for reading only |
| set (of constants) | family of names |
| bind | names apply to |
| gap (a value without a name) | has no name |
| carry (a FreeBSD section) | pull |
| Customize variable | Rename or retype |
| Name it | Name… (F2) |
| the listing | Assembly |
| Ghidra's guess | "not named yet: the decompiler's guess" |
| decision-N, ABI-N, ATL-N | removed from the UI |
| a NID as a list entry | `<NID> · no name yet` |

"Set" keeps one meaning only: the list of functions one application needs.

## 4. Screen anatomy

Every working screen has the same four columns under one top bar.

```
+----------------------------------------------------------------------------+
| orbatlas  [workspaces] | Header Review   context        unsaved  Save  ^K  |
+----+-----------------------+--------------------------+--------------------+
| Q  | Material              | Result                   | Evidence           |
| u  | what you read         | exactly what orbsdk gets | for the current    |
| e  | (code, manual page,   |                          | step only          |
| u  |  byte map, values)    | Confirmation + Undo      |                    |
| e  |                       | Next step (one card)     |                    |
|    |                       | All steps                |                    |
+----+-----------------------+--------------------------+--------------------+
```

- **Queue** is collapsed to a 52 px rail while an item is being worked on. It opens with the round
  button, with Ctrl+L, and by itself when the item becomes ready. While it is open the evidence
  column is hidden: the two never show together.
- **Material** switches by step: code for prototype steps, the manual page for documentation steps
  (board `Main`). The person can override the switch.
- **Panels that edit** (rename, name a global, split, FreeBSD's page) open in place of the evidence
  column. They are not modal windows. (Owner, 2026-10-15: they float over the columns in a window
  of their own instead, FreeBSD's page staying in the column; docs/ui/differences.md A12.)

| Workspace | Queue lists | Material | Result | Steps |
|---|---|---|---|---|
| Functions (`Main`) | functions | C, assembly, manual page | header fragment | name, returns, argument count, arguments, description, return values / errors, see also, ready |
| Structures (`Structures`) | API structures | byte map and field table | struct definition | name, size, fields, ready |
| Constants (`Constants`) | arguments whose callers pass numbers | values table | header fragment and call sites | names, applies to, unnamed values, ready |
| Module state (`ModuleState`) | internal structures, globals, ranges | byte map and field table | the C that uses it | none: optional proposals |
| Project (`Project`) | none | sets and libraries | list of generated files | none |
| Header (`Header`) | declarations in the file | the whole file | the selected declaration | none |
| Review (`Review`) | changes of a pull request | diff of header, manual, C | verdict | checks |

Structures holds only what reaches a header. Internal structures live in Module state, are created
from the code, have no "ready", and show the decompiled C as their result.

## 5. A widget library for egui

### 5.1 Can this be a library of blocks?

Yes, and the design was drawn so that it can. Seven screens are built from the same fourteen blocks
(section 5.4), and every dialog board is a variation of one edit panel. egui suits this: a block is a struct with a
builder and a `show` method, state lives where the caller puts it, and composition is a function
call.

One condition makes it work: **blocks take plain data and return what the person did. They never
touch the store, the decompiler or the generator.**

```
domain (names, measurements, generator)
        |  maps to
view models  (plain structs: strings, enums, small vecs)
        |  drawn by
blocks       (this library: egui only)
        |  return
actions      (an enum: AcceptProposal, Skip, Undo, Rename{..}, Cite{..}, OpenItem{..} ...)
        |  applied by
the app      (validates against the domain, updates state, re-maps to view models)
```

This buys three things:

- each board becomes a test case, drawn from a hand-written view model with no project on disk;
- the same block serves every workspace, because it knows nothing about functions or structures;
- a refusal is data (`Refusal { field, text, fixes }`), so "next to its cause" is the block's job
  and cannot be forgotten by a caller.

### 5.2 Layout of the crate

A workspace member, for example `crates/orbatlas-ui`, depending on `egui` only (and `egui_extras`
if tables need it). No dependency on the domain crates.

```
orbatlas-ui/
  theme.rs        colours, spacing, text styles, the two badges, the three source kinds
  atoms/          Tag, Badge, KeyHint, DiffLine, Field (label + input + inline refusal)
  blocks/         Shell, Queue, StepCard, ResultPanel, Confirmation, StepList,
                  EvidenceColumn, TokenMenu, HoverCard, EditPanel
  code/           CodeView (C), AsmView, ManualView, token model, find, selection, folding
  layout/         ByteMap, FieldTable, ValuesTable
  gallery/        every block in every state, as a runnable binary
tests/            one snapshot per board state
```

The upper half (`theme`, `atoms`, `blocks`) is generic enough to reuse in another egui application.
`code` and `layout` are specific to reverse engineering.

### 5.3 Rules for a block

1. A block is a struct built with a builder and consumed by `show(self, ui) -> Output`.
   Simple atoms implement `egui::Widget`.
2. Input is a view model borrowed for the frame. No `Rc<RefCell<Store>>`, no callbacks into the app.
3. Output is `Option<Action>` or a small struct of responses. The block never applies an action.
4. Transient UI state (text being typed, which popup is open, scroll position) is kept in egui's
   memory under an `Id` derived from a stable key the caller passes (a function NID, a struct name).
   Anything the domain cares about is in the view model, not in egui memory.
5. Colours and sizes come from `theme`. No literal colour in a block.
6. Every interactive element has a label or an accessible name. This is what tests and inspection
   tools find it by.
7. Keyboard shortcuts are declared in one table and consumed in one place per frame, so Enter means
   "accept the proposal" unless a text field has focus, and F2 always means "name".

### 5.4 The blocks

| Block | Draws | View model (essence) | Returns | Boards |
|---|---|---|---|---|
| `Shell` | top bar, four columns, rail | active workspace, context line, unsaved count, queue open | workspace switch, save, toggle queue | all seven screens |
| `Queue` | groups, rows with "left: ..." | groups of rows (title, note, tag, selected), scope (set or library) | open item, change scope, search | `Main`, `Structures`, `Constants`, `States` |
| `StepCard` | question, proposal, why, source, after-preview, buttons | `StepCard { question, proposal, reason, source, preview: Vec<DiffLine>, primary, secondary, input, refusal }` | accept, dismiss or skip, typed text, change source | `Main`, `StepVariants`, `NoMeasurement`, `Refused`, `Unnamed` |
| `ResultPanel` | generated text with changed lines marked | lines with a mark (plain, changed, will change, folded) and a status line | click on a declaration | all screens |
| `Confirmation` | what just changed, with Undo | text, tone (good or neutral) | undo | all screens |
| `StepList` | all steps with state and source kind | rows (label, value, state, kind) | jump to a step | `Main`, `Structures`, `Constants`, `Review` |
| `EvidenceColumn` | entries for the current step | entries (kind, text, where) | open an entry | all working screens |
| `TokenMenu` | context menu with fixed groups | header (what it is, destination badge), proposal, groups of items with key hints and disabled reasons | the chosen item | `Menus`, `FieldMenu` |
| `HoverCard` | card for a call, an unnamed function, a type | title, chips, body rows, footer hints | follow, pin | `Menus` |
| `EditPanel` | name and type form with live refusal | fields, proposal, quick picks, source, changed-lines count | apply, cancel, field edits, fix chosen | `Local`, `Global`, `Split`, `Ranges`, `Family` |
| `CodeView` | C with tokens, highlights, folding, find, selection | lines of tokens, highlight ranges (step, changed, selected), folds | token click or F2, cite line, follow | `Main`, `CodePanel` |
| `AsmView` | address, instruction, note | rows, link to C lines | select row, cite | `Assembly` |
| `ManualView` | sections with state and in-place filling | sections (state, body, proposals with ticks) | tick, typed text | `Main`, `Errors` |
| `ByteMap` + `FieldTable` | bytes with field shading, fields | bytes (letter, group, mark), fields | select field, open field menu | `Structures`, `ModuleState` |

`StepCard` is the block to get right first. It replaces today's Steps panel, where one explanation
is printed three times and the controls fall off the screen.

A sketch of the shape, not of final code:

```rust
pub struct StepCard<'a> {
    pub position: (usize, usize),          // "5 of 9"
    pub question: &'a str,
    pub proposal: Option<&'a str>,         // None draws the "no proposal" box
    pub reason: &'a str,
    pub source: Option<Source<'a>>,        // kind + text; None means "required"
    pub preview: &'a [DiffLine<'a>],       // what the result gets after this step
    pub input: Option<InputSpec<'a>>,      // "or type your own"
    pub refusal: Option<Refusal<'a>>,      // drawn under the field it names
    pub primary: Button<'a>,               // label, enabled, why not
    pub secondary: Option<Button<'a>>,
}

pub enum StepCardAction { Accept, Secondary, ChangeSource, Typed(String), Fix(usize) }

impl<'a> StepCard<'a> {
    pub fn show(self, ui: &mut egui::Ui, id: egui::Id) -> Option<StepCardAction> { /* ... */ }
}
```

### 5.5 What egui gives, and where it resists

Checked against the current release line (egui 0.36, September 2026). **Check which version the
project pins first**; several of these arrived in the last year.

- **Fixed columns** are egui's side panels left and right with a central panel split in two (the
  panel types were reworked in recent releases, so use the names of the pinned version). The current
  app appears to use dockable tabs; the redesign has a fixed layout, so docking and "Reset the
  layout" can go. That removes a dependency and a source of state.
- **Menus, hover cards and popups** exist in egui (a context menu on a response, hover UI, the
  popup and modal containers). The redesign needs no modal window except the two confirmations on
  board `Saving`.
- **Coloured code** is a `LayoutJob` with one section per token. Cache the job per line; rebuild only
  lines whose tokens changed. Use `ScrollArea::show_rows` so a long function draws only what is
  visible.
- **Per-token interaction** (hover, click, right click, F2 on the token under the cursor) is the hard
  part and already exists in the app in some form. Keep that code, move it into `code::CodeView`,
  and change its output from "do the thing" to "return the action".
- **Single-pass layout** is where egui resists. Right-aligned key hints, text that wraps beside a
  button and equal-height columns all need care. Put those patterns into atoms once (`KeyHint`,
  `Field`, a two-sided row) and never hand-roll them in a block.
- **Live preview in the code** is cheap in immediate mode: a pending edit is a field in app state,
  and the mapping to view models marks the affected lines "will change". No second code path.
- **Testing.** `egui_kittest` drives a UI closure, finds widgets by label through the accessibility
  tree, clicks them, and compares rendered snapshots. One test per board state gives a regression
  net for the whole design.
- **Inspection.** egui 0.35 added an inspection protocol and an MCP server that let an agent read
  and drive a running app through its accessibility tree. If the project can adopt it, an agent
  working on the UI can check its own work against these boards instead of asking for screenshots.

### 5.6 The gallery

A small binary that shows every block in every state from hand-written view models: the egui
equivalent of the canvas. It is the place to build a block before wiring it to the domain, and its
states are the snapshot tests. Suggested order of states: exactly the boards of section 10.

## 6. Behaviour rules that are easy to get wrong

- **One way to name an argument.** The context menu on an argument of the function being named either
  accepts the proposal or goes to the step. It never writes on its own (board `Menus`).
- **What blocks "ready".** A skipped part of the prototype blocks it, because the header would say
  less than the function takes. A skipped description, errors or see also does not (`StepVariants`).
- **Header and entered values must agree before ready.** `ResultPanel` shows a status line:
  "Matches everything you entered" or what is left out and why. `Header` shows the same per
  declaration ("the header says" against "you entered").
- **A refused edit changes nothing.** The typed value stays in the field, the result is unchanged,
  nothing is saved, and the card says all three (`Refused`).
- **Proposals in Module state are optional.** Accept and Dismiss are equal. A dismissed proposal
  stays dismissed until a new measurement changes it. There is no "ready" (`ModuleState`).
- **Moving an internal structure to a header** carries reading names over as proposals that still
  need a source. Nothing reaches a header silently (`Ranges`).
- **Long jobs run in the row they belong to**, with Cancel beside them, and never cover the screen
  (`Project`, `ProjectDialogs`).
- **Following a call does not move your step.** The step card and evidence stay on the function being
  named; a banner offers the way back (`CodePanel`).
- **A read-only library is a normal state**, shown with a neutral dashed banner. No red text.
- **Conflicts** are the first group of the queue and are not drawn when empty (`States`).
- **Folded text is honest.** Anything folded in a result panel says how many lines are folded and
  that all of them are in the file.

## 7. What moves where

| Today | Redesign |
|---|---|
| Menu bar: File, Edit, View, Go, Token, Store, Library | removed; Save in the top bar, the rest in Ctrl+K, right click, and Project (`Palette`) |
| Footer selectors: platform, firmware, SDK, compare | one context line in the top bar; settings in Project (`Project`, `Firmware`) |
| Status bar messages | a confirmation strip above the step card, or an inline refusal |
| Steps panel with Fill in / Evidence for it tabs | `StepCard` + `StepList`; evidence in its own column |
| Manual, Steps, FreeBSD's page tabs | manual page in the material column; FreeBSD's page on demand in the evidence column (`Errors`) |
| Summary card above the C | one facts line above the code; details in evidence |
| Customize variable, Name it, Name this value only (modal dialogs) | panels in the evidence column, with the code as the preview (`Local`, `Global`, `Split`) |
| Split here (refused in most cases) | removed; one "Split…" that picks the right kind |
| Structures view with API and image structures | Structures (API) and Module state (internal) |
| A new set / Bind to set dialogs | steps in Constants; "A new family" panel (`Family`) |
| Three stacked forms for a range | one question with three answers (`Ranges`) |
| Percent per function | "left: ..." naming what is missing |
| Job progress windows | progress in the row (`Project`) |

## 8. Order of work

Each stage leaves the app working and closes named problems from the owner's list
(1 dead ends, 2 what you see is not what you get, 3 feedback far from the action, 4 text three times,
5 internal vocabulary, 6 many ways to one thing, 7 everything visible at once, 8 progress that does
not explain itself, 9 the C competes with the work).

**Every stage restyles everything its screens show, the elements carried over from the old UI included, to the boards (owner, 2026-10-09). This is a refactor of the whole UI, not new blocks beside old ones. A stage is not done until its screens match their boards side by side, except where egui cannot (a font weight it lacks).**

| Stage | Work | Closes |
|---|---|---|
| 0 | Inventory of the current UI code. New crate with `theme` and atoms. Gallery binary. kittest harness with one snapshot. | none yet |
| 1 | Vocabulary pass over every label (section 3). Refusals moved next to their field. Confirmation strip with Undo. No layout change. | 3, 5 |
| 2 | `StepCard`, `StepList`, `ResultPanel` in Functions, replacing the Steps panel. The dead-end states (`NoMeasurement`, `Refused`). One path for arguments. | 1, 2, 4, 6 |
| 3 | `Shell`: fixed four columns, collapsing queue, evidence column. Docking and footer selectors removed. | 7 |
| 4 | `Queue` regrouped: your move, later, ready, not yours, conflicts. Scope by set or library. "left: ..." text. | 8 |
| 5 | `CodeView` returns actions. Step highlights and live preview. `TokenMenu`, `HoverCard`, `EditPanel` for local, global and split. Cite a line. | 9, 6 |
| 6 | Manual page as material for documentation steps. FreeBSD's page on demand. Assembly beside C. | 2 |
| 7 | Structures, Constants and Module state on the shared blocks. Internal structures moved to Module state. | 6, 7 |
| 8 | Project, Header, Review. | 2, 7 |
| 9 | Ctrl+K palette, shortcut sheet, menu bar removed. Empty and broken states. Firmware compare. | 5, 7 |

Stage 1 is deliberately small and comes first: it is text and placement only, and it removes two of
the nine complaints before any structural change.

## 9. To confirm before work starts

The boards assume the following about the tool. Each was flagged to the owner as an assumption.
A wrong one changes the content of a panel, not the layout.

1. The header writes `int f();` until every argument has a type, then the full list.
2. Constants: only a name of the person's own becomes a `#define`; FreeBSD's names come with the
   FreeBSD header and are not repeated.
3. An exported object is declared as `extern <type> <name>;`.
4. A type can be tried on the decompiler while it is typed, fast enough for a live refusal.
5. The decompiler gives a mapping between C lines and instruction addresses (needed for "Both" view
   and for citing a line).
6. When two FreeBSD sources disagree, the manual page is recommended over `syscalls.master`.
7. A function name that does not hash to its NID stays a reading label and does not reach the header.
8. Edits can be undone one by one, in any order, when nothing later depends on them.
9. Another firmware opens for reading only; names are made in the project's firmware.
10. A value can be named from the code (right click on a number), not only in Constants.
11. Review can list changes by what they do to a function, not by YAML lines.
12. Structures and Constants can be scoped by set, like Functions.
13. Messages of the form "not found: ... was not recorded" come from test fixtures. If they occur on
    real data they belong in the row of the library concerned (`States`).
14. `libSceTiny.names.h` was not seen; its tab in `Header` is a placeholder.
15. Docking is not needed once the layout is fixed.

Sample content on the boards is illustrative where the screenshots gave no data: typed names in the
panels, the function used for the internal structure's result, counts shown as `[N]`, and the
numbers of the set `orbsdk`.

## 10. The boards

Each is `<name>.dc.html` outside the repository (see the top). Interactive boards have several
states; these are the states that matter.

**Screens (interactive)**

| File | Screen | States to export |
|---|---|---|
| `Main` | Naming a function | argument step, description step (manual page), ready (queue open), queue open with set scope |
| `Structures` | Laying out an API structure | field step, split step, ready |
| `ModuleState` | Internal structures | first proposal, second proposal, nothing open, list open |
| `Constants` | Naming the values of an argument | each of the 4 steps, value left as a number |
| `Project` | Overview | idle, measuring, regenerating |
| `Header` | The whole file | partial declaration, complete declaration, structure |
| `Review` | A pull request | reject, accept with each of the 3 diff tabs |

**States of the step card**

| File | Shows |
|---|---|
| `Refused` | an edit refused, with the fix beside it |
| `NoMeasurement` | a measurement that cannot arrive, with three ways on |
| `Source` | "How do you know?", simplified |
| `StepVariants` | no proposal; two sources disagree; a skipped step |
| `Unnamed` | a function known only by its NID |

**In the code**

| File | Shows |
|---|---|
| `Menus` | six context menus and three hover cards |
| `Local` | rename or retype a local variable, refusals, a new structure in place |
| `Global` | name a global: variable, field, one of several alike, exported object |
| `Split` | split a register variable, a stack slot, name one value |
| `CodePanel` | find, folding and selection, after Follow it, a read-only library |
| `Assembly` | C and assembly side by side |

**Everything else**

| File | Shows |
|---|---|
| `Errors` | the ERRORS section, FreeBSD's page on demand, no page matches |
| `Palette` | Ctrl+K, and the shortcut sheet |
| `Saving` | unsaved edits, discard, quitting, a partial save |
| `Firmware` | another firmware, comparing two |
| `FieldMenu` | a field's menu, a refused type, kinds of structure |
| `Family` | a family from FreeBSD, names of your own, flags |
| `Ranges` | unnamed memory, moving it to a header |
| `ProjectDialogs` | open and new project, the store check, a firmware dump, a set from an application |
| `States` | empty and broken states |

## 11. Settled after checking the code (owner, 2026-10-08)

ATL-55.1 checked section 9 against the code. The owner settled each open point:

1. The header is exact only when the argument count and the float and stack bounds are settled
   (orbatlas decision-15); typed arguments alone do not make it exact. The result panel shows the C
   declaration; the C++ `f(...)` form is folded.
2. Constants reach the headers (the person's names as `#define`, FreeBSD's by including its header),
   but as a separate decision and task after stage 7. Until then the Constants board's result is for
   reading only.
3. An exported object is declared `extern <type> <name>;` where its size is measured: a decision and
   a task of its own.
4. `@return` and `@see` do not enter the header's comment. For the documentation steps the result
   panel shows the manual page.
5. A reading label never sits on an exported NID: an export's name must hash to it. The board
   changes, not the rule.
6. Undo is linear (the last edit first), with the list of unsaved edits; Redo stays.
7. Another firmware opens for reading only; the project's firmware is fixed when the project is made.
8. Skip, Park and Dismiss are the viewer's own state, kept beside the app's settings, not in orbdata.
9. The blocks are modules inside atlas-ui; no new crate.
10. Stage 1: atlas-api carries ids, and atlas-ui words them, so the vocabulary lives in one place.
11. "Preview in browser" stays, in Project.

## 12. Settled after the stages (owner, 2026-10-11)

docs/ui/differences.md listed where the app differs from the boards. The owner settled each open
point:

1. The source panel ("How do you know?") is rebuilt as the Source board draws it, in the evidence
   column; the old source form goes.
2. Ready is refused whenever the header would write less than the entry says, with what is missing
   named next to the refusal.
3. A library for reading only is either another firmware's or a store module outside the project;
   both open in the same read-only mode.
4. "Mark it unsure" on a structure stays, in the field's menu, not on the surface.
5. Bytes no field claims are "untouched bytes" ("4 untouched bytes at +0x34", "Leave them
   untouched"); "gap" leaves the user's text.
6. Project's platform, compare-to and SDK level are selects, as drawn.
7. The queue's view picker (all, sce, named, no name yet, conflicts, not exported) stays, as a
   filter in the search field, drawn to the boards.
8. Back is both ⌘[ and Alt+←.
9. Saving is per file: the files that pass check are saved, a file that fails is named with
   "Go to it" and "Undo that edit".
10. SEE ALSO also proposes the functions that share a caller.
11. A name-start SEE ALSO proposal needs a start longer than the prefix the whole library shares,
    up to a word boundary (sceKernelUnlink and sceKernelUnlinkat, not every sceKernel function).
12. ATL-55 closes after ATL-55.13, which brings what stage 9's sweep found still drawn the old way
    to the boards.

Data decisions settled the same day: decision-18 (a measured return layout, `pad_<offset>`),
decision-19 (constants and exported objects in the headers), decision-20 (PS5 beside PS4),
decision-21 (a set from a title's imports).
