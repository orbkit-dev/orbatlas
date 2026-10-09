# The evidence

The evidence is Functions' right-hand column. It shows what the current subject rests on, and is
not drawn while the queue is open, nor while a panel that edits stands in its place. It never shows a
conclusion without the measurement or the source behind it.

![sceTinyTakesPath's name step selected: its declaration's source, and the evidence for the step](img/evidence.png)

From top to bottom:

- **Evidence**, *for this step:* the step the card of [Steps](steps.md) shows, then one entry per
  fact that bears on it. Each says who says so (**measured**, **FreeBSD**, **you**), the fact in
  one sentence, arguments counted from 1 (*Argument 2 goes to sceTinyTakesPath as its argument 1.*,
  *The code shows at least 2 arguments. Nothing shows the most it takes.*), and where it is seen:
  the module and the address of the instruction, a FreeBSD page and its tree, or the call sites in
  other modules (the first three named, the rest counted). A place in the function's own code or
  a FreeBSD page is a link: clicking it scrolls the C to the line that instruction is on and
  selects it, or opens FreeBSD's page in the evidence's place. What the fact rests on in full (the
  method, its assumptions) is on the entry's hover. On an argument's step only that argument's
  facts are shown; a FreeBSD page that agrees with the measurement shows the prototype it
  declares, and a second page with the same one says *The same names and types.*; the ready step
  shows how much of what the header rests on is settled, then each part still open with what could
  settle it. The header's own lines are never repeated here: they are the result's.

- **Facts of its code**: every fact the one line over the C sums up ([The code](code.md)), each
  going to the line it is seen on, or reading the function it names as a call followed is;
- under a line, **the function**: where its prototype comes from, marked as in the declaration (●
  yours: goes to the header; ○ not named yet: the decompiler's guess, and why nothing better is
  known), the precise words on its hover; and **the token** selected in the C: what its name or
  value rests on, or *select a token of the C*.

Selecting another step or another token changes the entries. Only what bears on the step is
shown; the rest opens with the step it bears on: *Only what bears on this step. Click an entry to
jump to its line or page.*
