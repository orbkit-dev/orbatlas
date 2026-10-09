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
  says it is a judgement, then how many values come from each kind of source with the steps that
  hold them (*2 values were read from the code.*, *name, returns*), then either *No measurement
  is pending and nothing conflicts.* or how much is settled and each part still open with what
  could settle it. A name proposed for an argument and not picked stays, marked **not chosen**.
  Several places are listed one under another, the first few named and the rest counted; a call
  site in the function's own image is a link that reads its caller as a call followed is. A
  console run's log and a site in another module that is not open are said, not linked. The
  header's own lines are never repeated here: they are the result's.

The column shows nothing else: the facts of the code open from their line over the C, and what
the token selected rests on is under the C ([The code](code.md)).

Selecting another step or another token changes the entries. Only what bears on the step is
shown; the rest opens with the step it bears on: *Only what bears on this step. Click an entry to
jump to its line or page.*
