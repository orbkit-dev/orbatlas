# ATL-55: where the app differs from the boards

One list of every difference the redesign stages reported, merged. Sources: the notes and
acceptance criteria of ATL-55.1 to ATL-55.10 and ATL-55.12, the ATL-55.1 report,
docs/ui/redesign.md sections 9 and 11, the coordinator's stage 7 and 8 reports, and the open tasks
(ATL-46, ATL-52, ATL-55.11, ATL-56.x, ATL-58).

**Stage 9 (ATL-55.11) is not included yet**: it is still running. What earlier stages left to it is
listed at the end, not counted. ATL-55.13 (the last sweep, docs/ui/redesign.md 12) marks what it
closes under each item and lists, at the very end, what its walk over every screen still found
different from the boards.

| Group | Items |
|---|---|
| 1. Needs backend work | 28 |
| 2. Needs a decision | 6 |
| 3. Board should change | 11 |
| 4. egui limits | 9 |
| 5. Performance | 9 |
| 6. Accepted additions | 12 |
| Unclear | 12 |
| Left to stage 9 (not counted) | 8 |

The kind of each item is its group. "Covered" names an existing task that already covers it, or says
none. "Stage" is the task that reported it.

---

## 1. Needs backend work

Each item Bn is task ATL-59.n (parent ATL-59).

Each item: what the board shows, what the app does, what the backend would need, a proposed task
title.

### Console runs

**B1. Measure it on the console.** Board NoMeasurement. Board: a button that runs the measurement on
the console. App: drawn disabled. Stage ATL-55.4.
Backend: a command that starts a console run for a step's open element and ingests its result.
Proposed: *A step's open element is measured by a console run started from orbatlas.*
Covered: ATL-52 (direction only, not yet split into tasks).

**B2. A console run as a jump target.** Board Main evidence. Board: a run's entry leads to the run.
App: not a jump; the run's log line is on the hover. Stage ATL-55.12.
Backend: a query for a run's record (what was called, what came back, its log), addressable from an
evidence entry's `Where::Run`.
Proposed: *A console run's record is a query; an evidence entry opens it.*
Covered: none (ATL-52 is the direction).

**B3. ERRORS seen by a run.** Board Errors. Board: the "not measured" note says a console run that
returns an error marks it as seen. App: the sentence is left out; nothing marks an error seen.
Stage ATL-55.8.
Backend: errors returned in a run's record, matched to the ERRORS entries, as a fact per entry.
Proposed: *An error a console run returned is marked as seen in the function's ERRORS.*
Covered: none (depends on B1/B2, ATL-52).

### Opening and naming

**B4. Jump to a module the project has not opened.** Board Main evidence (call sites). Board: every
call site is a jump. App: a site in a module the project has not opened is not a jump.
Stage ATL-55.12.
Backend: the C (or listing) of a module outside the project's libraries, for reading only.
Proposed: *A call site in a module the project has not opened opens that module for reading.*
Covered: none. Related: D3 (what "read only" means).

**B5. Names from strings.** Boards Main, Unnamed. Board: a name proposed from a string in a module,
checked against the code ("the tool tried every string in the image"). App: the wording exists
(`By::SonyString`) but no data path proposes a function name from a string; names come from
ps4libdoc's list only. Stage ATL-55.1 #7, ATL-55.12.
Backend: a search of an image's strings for names that hash to an unnamed export's NID, as a
proposal with its source.
Proposed: *An unnamed export is proposed a name found among the image's strings that hashes to its
NID.*
Covered: ATL-59.5, done: `Session::proposed_name` tries every string of the image as it is loaded
(its symbol string tables left out) after ps4libdoc's and sce_symbols' lists
(`atlas_choices::name_strings`, `atlas_app::image_strings`), read once per image; the name step
proposes it as `By::SonyString` (the image), the address in its source line. The no-proposal box still says "No
name the tool knows hashes to …": it cannot tell an image searched from one the store lacks.

**B6. Sets across libraries.** Queue (Main, Structures, Constants). Board: "set: orbsdk · 31
functions from 5 libraries", each row's library on its right; Structures and Constants scoped by
set too. App: a set is its members within the library shown; Structures and Constants take the
library only. Stages ATL-55.1 #12, ATL-55.6, ATL-55.9.
Backend: a scope `Library | Set` on function_list, layouts and constants, rows carrying their
library, the libraries merged in atlas-app (performance risk: about 200 ms per library today).
Proposed: *A set spans libraries: the queue, Structures and Constants are scoped by set.*
Covered: none.

**B7. Another firmware, read only, and compare.** Context line popover, board Firmware. Board:
another firmware opens for reading only; two firmwares compared per function. App: the pick is
viewer state, sent nowhere; no answer changes. Stages ATL-55.1 #9, ATL-55.5; settled 11.7.
Backend: queries for the viewed firmware (or the selection carried with each query) and a compare
query (same / differs / not in, with the code diff); the domain has `Session::select` and
compare.rs, atlas-api exposes neither.
Proposed: *Another firmware is read and two are compared through atlas-api.*
Covered: ATL-55.11 covers the UI (firmware compare); the backend part: none.

### Code view

**B8. Trial of a global, split or value.** Boards Global, Split, Menus. Implemented in ATL-59.8:
the code itself previews pending global, split and individual value names through `Atlas::trial`,
as it does a local's name and type. Several pending global choices use the same batch as Apply.
The session and live decompiler reader are restored after each trial, including a refused one;
nothing is saved or counted as an edit. Trials may restart the decompiler; ATL-56.3 speeds that
path up later. Stages ATL-55.1 #4, ATL-55.7.

**B9. Name and type as one edit.** StepCard, edit panels (Main, Structures). Board: one answer, one
confirmation, one Undo. Implemented in ATL-59.9: a card or panel submits its changed name and
type as one atomic grouped command, with one confirmation and one history entry. One Undo
reverts both; the after-preview includes both. Stages ATL-55.4, ATL-55.9.
Covered: ATL-59.9 (atomic grouped command, one history entry and confirmation).

**B10. Every function that touches a global.** Token menu on a global. Board: "Show every function
that touches it" lists those functions. App: opens the global's range in Module state.
Stages ATL-55.7, ATL-55.9.
Backend: a query of the functions that read or write a global (cross-references), with the access
kind.
Proposed: *A global lists every function that reads or writes it.*
Covered: none.

**B11. "No call site calls it directly".** Facts line over the C. Board: says so for a function
only reached indirectly. App: the fact is not there. Stage ATL-55.7.
Backend: a fact for a function with no direct call site (indirect or none).
Proposed: *The facts line says when no call site calls a function directly.*
Covered: none.

**B12. Find over the whole library.** Code view Find. Board: find in this function or in every
function of the library. App: the library option is listed disabled ("not there yet").
Stage ATL-55.7.
Backend: a search query over the C (or listing) of every function of a library, with places.
Proposed: *Find searches the C of every function of the library.*
Covered: none.

**B13. Decompiler-side type refusal.** Boards Local, FieldMenu. Board: "the decompiler cannot put a
24-byte structure into an 8-byte register" refused as typed, with a fix. App: refusals by rule and
their fixes exist (Structures shows a refused type with its fix, ATL-55.9); no stage says the
register-width check was added. Stage ATL-55.1 #4.
Backend: a rule that compares a type's size with the register or slot width, refused before decomp
runs. To confirm first whether it exists.
Proposed: *A type too wide for its register or slot is refused as it is typed.*
Covered: none.

### Manual page and assembly

**B14. FreeBSD's page per tree.** Board Errors (FreeBSD's page on demand). Board: tabs "FreeBSD 11 |
9". App: the matched tree's page only. Stage ATL-55.8.
Backend: the page read from every pinned tree that has it.
Proposed: *FreeBSD's page on demand reads every pinned tree's page, one tab each.*
Covered: ATL-59.14, done: `ManualPage::trees`, a tab per tree, pulls from the matched tree alone.

**B15. "Passed along, not an argument".** Board Assembly (arguments strip). Board: a register that
is passed through is marked so. App: names each register's argument only. Stage ATL-55.8.
Backend: a fact per argument register: an argument, or passed along untouched.
Proposed: *The assembly's argument strip says which registers are passed along, not arguments.*
Covered: ATL-59.15, done: `Listing::passed_along`, from the flows (ABI-53) and uses (ABI-46), above the count settled and below the measured ceiling.

**B16. "What it does" column.** Board Assembly. Board: a separate column per instruction. App: the
listing's comments inline. Stage ATL-55.8.
Backend: each listing line's note as its own field, not part of the line's text.
Proposed: *Each instruction's note comes apart from its text, for the assembly's "what it does"
column.*
Covered: ATL-59.16, done: `ListingLine::note_at` and `notes`, the column beside the C.

**B17. Why a SEE ALSO page is proposed.** Board Main (see also step). Board: the specific reason.
App: only "shares a structure, a family of names or a caller". Stage ATL-55.8.
Backend: the reason per proposed page as a fact naming what is shared.
Proposed: *A proposed SEE ALSO page says what it shares, by name.*
Covered: ATL-59.17, done: `SeeAlsoWhy`, the page matched or the start of the name shared; ATL-63, done: a start longer than the prefix the library shares, to a word boundary, and the functions a caller calls with it, the caller named (`SeeAlsoWhy::Caller`, redesign.md 12.10-12.11).

### Wording from facts

**B18. A conflict row's sentence.** Queue, Conflicts group. Board: "1 argument entered, the code
reads 2". App: typed entered counts and measured bounds, worded by the UI for integer, float and
stack arguments and for a measured floor or ceiling. Other faults use a generic conflict sentence.
The exact checker diagnostic is shown on hover in both cases. Stage ATL-55.6.
Backend: `ListRow.conflict` carries typed count facts where available, with the fault code and
exact diagnostic retained for every conflict.
Proposed: *A conflict comes as facts, worded by the UI as the board does.*
Covered: ATL-59.18, done: counts and diagnostics produced together by the checker, generic fallback
for other faults, UI wording and exact diagnostics on hover; synthetic controls and atlas-fake.

**B19. Header's evidence sentences.** Board Header ("This declaration"). Board: sentences such as
"The name hashes to its NID". App: the entry's sources (Cited) in plain words. Stage ATL-55.10.
Backend: a declaration's evidence in HeaderPreview as facts (kind, source, where).
Proposed: *A declaration's evidence in Header comes as facts, worded as board Header does.*
Covered: ATL-59.19: `HeaderDeclaration::evidence` carries the name's hash, sourced choices,
measured argument bounds and structure accesses, with source, location and precise detail;
atlas-ui words them in the existing EvidenceColumn. Checked over atlas-fake and on libkernel.

### Structures, Module state, Constants

**B20. Move it to Structures.** Boards Ranges, ModuleState. Board: an image structure moved to the
API's structures, its reading names proposed. App: the move card drawn, its button disabled with
why. Stages ATL-55.1, ATL-55.9.
Backend: a command that carries an image structure into names/ as an API structure.
Proposed: *An image structure moves to Structures, its reading names proposed.*
Covered: ATL-59.20, done (decision-18): measured/ `<lib>:<nid>:ret`, `Edit::MoveToStructures`, the card's
button, the reading names proposed in Structures.

**B21. Padding proposals.** Board Structures. Board: padding proposed for unclaimed bytes. App: none
proposed. Stage ATL-55.9.
Backend: a proposal (with its edit) for unclaimed bytes between fields.
Proposed: *Structures proposes padding for the bytes no field claims.*
Covered: ATL-59.21 and ATL-59.29, done: proposed in Module state as `uint8_t pad_34[4]`, a mechanical
name (decision-18).

**B22. Constants: a person signs off "ready"; a value left a number by choice.** Board Constants.
Board: a ready step the person judges; "leave 19 a number, by your choice". App: ready is computed
("a family's names apply to it"), no sign-off; no record of a value left a number.
Stages ATL-55.1 #2, ATL-55.6, ATL-55.9.
Backend: names/ schema additions (decision first): a per-argument ready edit and a "left a number"
choice; constant_argument reads them.
Proposed: *An argument's values are signed off as ready, and a value left a number by choice, in
names/.*
Covered: none.

**B23. Constants in the headers.** Board Constants (result). Board: `#define` of your own name in
the library's header. App: the generated headers carry no constant; the result is for reading
only. Stage ATL-55.1 #2; settled 11.2 ("a separate decision and task after stage 7").
Backend: generator work (order, section, provenance, clash check against FreeBSD's names) after a
decision.
Proposed: *Constants reach the headers: your names as #define, FreeBSD's by its header.*
Covered: ATL-59.23 (decision-19): the header writes a set's FreeBSD family as an `#include`, a
person's names as `#define`s after the prototypes, and the result shows those lines; check refuses
a name FreeBSD's pinned headers define (`freebsd-name`).

**B24. Exported objects as `extern`.** Board Global (exported object state). Board: a header badge,
`extern <type> <name>;`. App: objects reach no header (ATL-16's rule). Stage ATL-55.1 #3; settled
11.3 ("a decision and a task of its own").
Backend: decision amending ATL-16's rule, then an `extern` section held to the export's measured
size.
Proposed: *An exported object whose size is measured is declared extern in its header.*
Covered: ATL-59.24, done: measured/ `objects` (st_size), the generator's objects section, the panel's
header line.

### Project and Review

**B25. A new set from an application.** Board Project. Board: "A new set from an application…".
App: disabled; nothing reads a program's imports. Stage ATL-55.10. Needs a decision first (what a
set from a program is, where its imports come from).
Backend: read a program's imports into a set's members.
Proposed: *A set is made from the imports of a program.*
Covered: none.

**B26. A dump's platform and firmware read from it.** Board ProjectDialogs. Board: "Read from the
dump". App: the dump is copied unread; platform and firmware are typed. Stage ATL-55.10.
Backend: firmware and platform detection from a dump before it is copied.
Proposed: *A firmware dump's platform and firmware are read from it before it is added.*
Covered: ATL-59.26, done with ATL-66.2: `Atlas::dump_at` (`DumpRead`), read as the folder is typed, the job asked with what it read; the firmware asked only where the firmware table states none for what the dump carries.

**B27. Add a dump to another store.** Board Project. Board: "Add an 11.00 dump to it…". App:
disabled; jobs add only to the project's own store. Stage ATL-55.10.
Backend: a store job that takes a store other than the project's.
Proposed: *A store job adds a dump to a store other than the project's own.*
Covered: none.

**B28. Several pull requests in Review.** Board Review. Board: a list of open pull requests. App:
only the review open; atlas-api keeps one. Stage ATL-55.10.
Backend: several reviews kept, and a list query.
Proposed: *Review lists every pull request, each review kept.*
Covered: none.

---

## 2. Needs a decision

**D1. "How do you know?" simplified.** Board Source. Board: its own panel for the source. App: the
existing source form, opened by "change" under the card, once something is typed (a proposal
carries its own source). Stage ATL-55.4. Covered: ATL-55.14 (redesign.md 12.1: rebuilt as drawn, in the
evidence column; the old form is gone).

**D2. Ready and the header/entry agreement.** StepCard ready step. Board: ready blocked until the
header matches what was entered. App: blocked while a prototype part is open or skipped; agreement
is said by the status line, not enforced beyond the backend's own refusal. Stage ATL-55.4.
Covered: none (decision-15 covers an unspecified declaration only).
Question: does ready refuse whenever the header writes less than the entry, or only where check
refuses today?

**D3. What is a read-only library?** Queue tag "read only", Project's read-only library row with
"Read its code". Board: libraries one can read but not name. App: no tag, no row; no read-only
library exists in the data. Stages ATL-55.6, ATL-55.10. Covered: none.
Question: is a read-only library another firmware's (11.7), a module of the store outside the
project, or both? Its backend follows from the answer (see B4, B7).

**D4. "Mark it unsure" on a structure.** Board Structures. Board: no unsure mark. App: kept
(`StructureUnsure`); ATL-55.1 listed it as having no place. Stage ATL-55.9. Covered: none.
Question: keep the unsure mark, or drop it from the UI (and the API)?
Closed by ATL-55.13 (12.4): kept, in every field's menu (Mark it unsure / Not unsure any more), off
the kind's panel.

**D5. "gap" for unclaimed bytes.** Structures, byte map. Board vocabulary (section 3) retires
"gap" for the step kind; Structures also says "gap" for bytes no field claims. App: not reported
as settled. Stage ATL-55.1 (vocabulary). Covered: none.
Question: is the unclaimed-bytes sense renamed too, and to what?
Closed by ATL-55.13 (12.5): "untouched bytes" in Module state (`4 untouched bytes at +0x34`, Leave
them untouched, left untouched, a field row with no name and no access); "gap", "gaps" and
"after-preview" are retired words held by tests/plain.rs.

**D6. Choice chips or selects.** Project, "What you are looking at". Board: selects for compare,
SDK, platform. App: choice chips. Stage ATL-55.10 reported it as egui's; egui has a combo box, so
this is a choice, not a limit. Covered: none.
Question: chips (all options visible) or a select, as drawn?
Closed by ATL-55.13 (12.6): platform, compare to and SDK level are selects (atoms::Select, egui's
ComboBox styled to the board); the firmware stays a fixed line (C8).

---

## 3. Board should change (the app is right)

**C1. Retired words.** Token menu, Family, Global, Ready evidence. Board: "Name it…", "Name it X",
"this image only", "contradicts". App: "Name…", "Call it X" / "Accept X", "for reading only",
"conflicts" (section 3, held by tests/plain.rs). Stages ATL-55.7, ATL-55.9, ATL-55.12.

**C2. "all saved in names/<lib>.yaml".** Top bar. App: "all saved", no internal path (section 3).
Stage ATL-55.5.

**C3. RETURN VALUES proposed.** Board Main / Errors. Board: a proposal from the code to accept.
App: "Written from the code"; the generator writes it, nothing to accept; the person's own text is
the returns_doc edit. Stages ATL-55.4, ATL-55.8.

**C4. `@return` / `@see` in the header.** Board Main, steps 6 and 7. Board: the after-preview adds
`@return` / `@see` to the header's comment. App: those steps show the manual page (11.4).
Stage ATL-55.1.

**C5. The `int f();` rule.** Board Main / ResultPanel. Board: `int f();` until every argument has a
type. App: `<returns> f();` until the argument count and float/stack bounds are settled
(decision-15); C++ `f(...)` folded (11.1). Stage ATL-55.1.

**C6. Reading label on an export.** Board Unnamed. Board: a "label for reading only" variant on an
exported NID. App: not offered; an export's name must hash to it (11.5). Stages ATL-55.1 #7,
ATL-55.4.

**C7. Undo in any order, per-edit save.** Board Saving, unsaved list. Board: undo any edit, "2
minutes ago", "2 of 3 edits saved". App: linear Undo, Redo kept, save per file (11.6).
Stage ATL-55.1 #8. (Saving board is stage 9's.)

**C8. Firmware chosen at creation.** Board Project ("What you are looking at"). Board: firmware a
select. App: a fixed line; `ProjectChange::Firmware` refused once set (11.7). Stage ATL-55.10.

**C9. `libSceTiny.names.h` is real.** Board Header. Board: a placeholder tab. App: the generator
writes it (NID defines); also `<lib>.unprefixed.h` and system-image headers exist with no tab on
the board. Stage ATL-55.1 #14. Whether stage 8's Header shows every file is not stated.

**C10. Refused's diff lines.** Board Refused. Board: -/+ lines unfilled, where Review's are filled.
App: DiffLine fills both, one atom. Stage ATL-55.2.

**C11. Fonts.** Every board. Board: rendered in a fallback font. App: JetBrains Mono, the spec's.
Stage ATL-55.10.

---

## 4. egui limits

**E1. No font weight 500.** Every board. App: Regular or Bold. Every stage.

**E2. Row height.** Every board. Board: CSS line-height 1.5. App: egui's row height. ATL-55.2.

**E3. Dashes and italics.** Dashed destination badge, italics. App: egui's 3/3 dashes, synthesized
italics. ATL-55.2.

**E4. Single-pass layout.** Field atom, top bar, rail. App: a field's note reserves a fixed width;
what the bar and the rail say is read one frame late. ATL-55.2, ATL-55.5.

**E5. Radio buttons.** Boards Local, Global. App: egui's radio style. ATL-55.7.

**E6. Narrow columns wrap or truncate.** Find bar wraps; material head truncates "a reading aid,
never the output" (board wraps); Header card's Enter hint drops under its button; the code box hugs
the code up to the column. ATL-55.6, ATL-55.7, ATL-55.10.

**E7. Rows of different heights.** Code view. App: show_viewport, not show_rows (no visible
difference expected). ATL-55.7.

**E8. Match marks on the scrollbar.** Code view Find. Board: marks on the scrollbar. App: none;
egui's scroll area has no marks (custom painting needed). ATL-55.7.

**E9. Cmd for Ctrl.** Top bar, key hints. Board: Ctrl+K, Ctrl+L. App: Cmd on macOS (egui's COMMAND
modifier), Ctrl elsewhere. ATL-55.5. (A board change as much as a limit.)

---

## 5. Performance

Measured on libkernel, release, owner's store.

**P1. `layout` cold 47 → 537 ms.** Structures, opening a structure. Accesses and uses added in
stage 7. Stage ATL-55.9. Covered: none. (Warm 0.7 ms.)

**P2. `layout_steps` 31 s for 530 rows, worst row 6 s.** Structures steps. Same on main; the queue
avoids it by reading progress. Stage ATL-55.9 (and ATL-55.6: why Structures rows had no "left").
Covered: none.

**P3. `function_list` first 589 ms (about 90 ms of it "left"), 277 ms after an edit.** Queue.
Stage ATL-55.6. Covered: ATL-56.2.

**P4. One function's steps (fill_in) ~690 ms after an edit** on one libkernel function. Step card.
Stage ATL-55.6. Covered: ATL-56.2.

**P5. A pending local name's trial 279 ms, 524 ms for another value, 246 ms again; a typed type
~0.7 s per value.** Code view preview. The store timing test of it fails under the parallel run,
passes alone. Stages ATL-55.1 #4, ATL-55.7, ATL-55.10, ATL-55.12. Covered: ATL-56.3.

**P6. Every edit restarts the decompiler (~0.7 s to new C).** Code view after any edit.
Covered: ATL-56.3.

**P7. "Steps fresh" close to its 500 ms limit (129-410 ms), Loading seen once.** Step card after an
edit, queue open. Stages ATL-55.5, ATL-55.6. Covered: ATL-56, ATL-56.2.

**P8. Per-line LayoutJob cache and rows in view only not done.** Code view. ATL-55.7 AC #7 left
open. Covered: ATL-55.7 (its open AC).

**P9. Small regressions in stage 8: header cold 1101 → 1141 ms; progress settled 1717 → 1846 ms.**
Header, Project. Stage ATL-55.10. Covered: none. (Opening a library cold, ~2.1 s then ~5.7 s, is
older: ATL-56.4.)

---

## 6. Accepted additions (not on the boards)

**A1.** The "view" picker under the search (all, sce, named, no name yet, conflicts, not exported;
ATL-39). Queue. ATL-55.6.
Closed by ATL-55.13 (12.7): a filter inside the search field (`all ▾`, teal once it narrows), its
menu drawn as the boards draw one.

**A2.** "Split here" kept in the API and the palette (left the menu). ATL-55.7.

**A3.** Facts line over the C ("Facts of its code", a click lists them). ATL-55.12.

**A4.** Result panel: "The change is checked when you apply it." and "Not written now: <why>".
ATL-55.5 (owner), ATL-56.1.

**A5.** Family name field in the Family panel. Constants. ATL-55.9.

**A6.** Remove a family keeps a small confirmation. Constants. ATL-55.9.

**A7.** Store checked as it is typed. ProjectDialogs. ATL-55.10.

**A8.** "Add a title…". Project. ATL-55.10.

**A9.** "Preview in browser" (11.11). Project. ATL-55.10.

**A10.** Redo kept (Edit menu, ⇧⌘Z) (11.6). ATL-55.3.

**A11.** Button as a sixth atom (Field's fixes need it). Gallery. ATL-55.2.

**A12. Panels that edit float over the columns.** Boards `Main`, `Local`, `Global`, `Split`,
`Source`, `Family`, `ModuleState`, `Structures` (redesign.md 4). Board: a panel that edits is drawn in
the evidence column's place. App: every such panel (the token menu's, a source, a family, a type of
its own, a family's type, a field's) opens in one window, `blocks::FloatingPanel`, over every view:
never modal, dragged by its head, opened where it was left for the session, at first over the
evidence column; it stays open, with what is typed in it, whatever the code view shows (C, Assembly,
Both, Manual page, Call sites), when a call is followed and when another view of the same function
is chosen; its head says what it is and closes it (×), as Cancel and Esc do; the queue no longer
folds for it, and the evidence stays under it. FreeBSD's page stays in the evidence column. Owner,
2026-10-15: "teraz mam taki problem że każdy "popup" który mamy wyskakuje w prawej wąskiej kolumnie
- tam gdzie zwykle jest evidence. Z tym że znika kiedy ktoś uruchomi c + assembly. Więc powiedzmy że
ustawiam sobie return type, chce wpisać dowody z biblioteki - jak włączę widok callsites to znika mi
prawa kolumna i nie mogę wpisać. I tak jest z każdym z tych formularzy które się wyświetlają w
prawej kolumnie. Trzeba zmienić ten design żeby one wyskakiwały w pływającym okienku które jest
zawsze na wierzchu". The window is wide by default (a form's width, 520 px, or the evidence column's
where that is wider; never wider than the screen) and resizable by its right and bottom edges and
its corner (to 320 px at least), its size kept for the session; what it holds is laid out at its
width and wraps there, nothing cut at its right edge. Owner, 2026-10-16: "ucina formularz …
bardzo się uparłeś żeby te okienko było wąskie, a to bez sensu". Tests: tests/floating.rs (every
panel it hosts checked inside it at its first and its least width, support::fits),
tests/columns.rs.

---

## Unclear

**U1.** clock_gettime under a libSceTiny.h title (Constants, stage 7, coordinator's report): the
notes do not say what the board shows there; likely the result's title names the library while
the fragment is of a FreeBSD function. Needs the side-by-side image to place.

**U2.** Module state's proposals are not on tiny (ATL-55.9): a fixture gap (tiny has no global with
proposals), so the board's Accept/Dismiss state has no side-by-side. Test data, not product.

**U3.** In tiny an after-preview of a carry says the page would not be written: the preview reads
the pinned FreeBSD trees, not tiny's own pages (ATL-55.4, ATL-55.8, ATL-57). Fixture-only, or a
backend gap if a project may carry its own pages.

**U4.** SEE ALSO: "accept the ticked pages" needed a list edit (ATL-55.4); stage 6 ticks the pages,
but does not say whether they are taken as one edit.

**U5.** Owner (ATL-55.8): the after-preview diff and result showed raw mdoc. Stage 6 draws the page
from the rendered result; the diff is not stated.

**U6.** The queue's fold-while-worked-on / open-on-ready rule was wired for Functions only
(ATL-55.5); no later stage says Structures, Constants and Module state follow it.

**U7.** The summary card and the code head ("← back", hint) were left for stage 5 (ATL-55.6);
ATL-55.7 does not say they went.

**U8.** The step card draws its proposal before its reason; StepVariants' pick puts the reason first
(ATL-55.12b). UI only, not done, no reason given.

**U9.** Enter = Follow and Space (keep the card open) not bound (ATL-55.7). UI only; may land with
stage 9's shortcut sheet.

**U10.** An argument's menu tells arguments apart by place on the line, not by register
(ATL-55.4). Not visible; may matter for a register passed along (B15).

**U11.** Inventory items with no place (ATL-55.1 3.10) not reported since: "Bind to {structure}",
"Merge with…" / "Name it as a scalar" in range forms (ATL-55.9's "one question with three answers"
may have removed them), "updating…" corner.

**U12.** Header tabs for every generated file (C9): whether stage 8's Header shows names.h,
unprefixed.h and system-image headers is not stated.

---

## Left to stage 9 (ATL-55.11), not counted

- Menu bar, status bar and notes bar still drawn (every stage).
- Ctrl+K opens today's palette; the board's also finds functions, NIDs, addresses, pages.
- No close matches / "Search every library instead" for a search that finds nothing (board States);
  may need a cross-library search query (see B6).
- Board Unnamed: "the check runs on every letter" needs a NID-hash query in atlas-api (atlas-ui
  cannot hash).
- Board Saving (see C7).
- Firmware compare UI (backend in B7).
- Shortcut sheet (`?` refused by `chord()` today).
- Menu items with no place: Copy the declaration, Next / Previous step, "hide the notes".
- ATL-55.13: of this list, the menu bar, status and notes bars, the palette, close matches, the
  check on every letter, Saving, the firmware compare UI and the shortcut sheet are ATL-55.11's
  (done); Copy the declaration and Next / Previous step are in the palette.

---

## After ATL-55.13: the walk over every screen, board beside app

ATL-55.13 brought what stage 9's sweep found still drawn the old way to the boards: no view,
component or shell draws a default egui widget or writes a colour (tests/gallery.rs
`no_view_draws_a_default_widget_or_a_colour_of_its_own`, with its controls); the old Theme is gone,
every view draws from the tokens; Name this function is an EditPanel (board `Unnamed`'s reading
label); the page reader's head, the material under a documentation step's card (SEE ALSO, FreeBSD's
sections), an argument's values (an InfoCard), Split's refusal and the states' words ("choose a
function", "Loading…") use the atoms and the muted note; the dead StepPanel, summary card, StepRow,
Pill and modal panel are removed. Words: the facts' sections are worded by their kind ("in its
image," for the backend's "reached by (this image)"); "no after-preview: …" is "What this step
changes cannot be shown: …". 12.4 to 12.8 are done (D4, D5, D6, A1 above; Back on ⌘[ and Alt+←,
the key map taking a list of keys, the sheet saying both).

Every board was drawn (headless Chromium) beside the app's image of the same screen over tiny's
recordings. What still differs, with its reason:

| Where | What differs | Why |
|---|---|---|
| Every board | weight 500, CSS line-height, dashes, italics (E1-E3) | egui |
| Project | the select's ▾ is egui's triangle, not the browser's chevron | egui (ComboBox) |
| Local, Global | radio buttons in egui's style (E5) | egui |
| Every input | the text field is egui's TextEdit in the board's box | egui |
| The page reader (an evidence entry's page) | drawn through Prose since the ATL-55.13 follow-up, in a card section by section as board `Errors` draws FreeBSD's page, every section open; what differs: no "a reference, never edited" tag or tree chips (the reader shows any page, the generated ones too), and no pulled / not offered status (the reader is not a step's) | the reader reads a page; FreeBSD's page on demand (FreebsdPage) is the step's and is drawn as the board |
| Errors, Main | Find over the whole library, ERRORS seen by a run, a run as a jump (B1-B3, B12) | backend: ATL-59.1 to 59.3, ATL-59.12 |
| Unnamed | Places to look for candidates; a label on an exported NID (C6) | backend: ATL-59.5; decision 11.5 |
| Project | Add a dump to another store, a set from an application, read a dump's platform (B25-B27) | backend: ATL-59.25 to 59.27 |
| Review | several pull requests (B28) | backend: ATL-59.28 |
| Main queue | a set across libraries (B6) | backend: ATL-59.6 |
| Code view | scrollbar marks (E8) | egui (E8) |
| Constants | sign-off of ready, a value left a number (B22) | decision first: ATL-59.22 |
| Global | an exported object as `extern` (B24) | decision: ATL-59.24 |
| Structures, Module state | Move it to Structures (B20), padding names | ATL-59.20 (in progress) |
| Firmware | only refusals on the real data (one firmware measured) | data: a second firmware |
| Top bar | "all saved", not "all saved in names/<lib>.yaml" (C2) | board should change |
