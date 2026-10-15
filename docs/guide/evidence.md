# The evidence

The evidence is Functions' right-hand column. It shows what the current subject rests on, and is
not drawn while the queue is open, nor beside Both; a panel that edits floats over it in its own window
(see [the screen](README.md)), and the evidence stays under it. It never shows a
conclusion without the measurement or the source behind it.

![sceTinyTakesPath's name step selected: its declaration's source, and the evidence for the step](img/evidence.png)

From top to bottom:

- **Evidence**, *for this step:* the step the card of [Steps](steps.md) shows, then one entry per
  fact that bears on it. Each says who says so (**measured**, **FreeBSD**, **you**), the fact in
  one sentence, arguments counted from 1 (*Argument 2 goes to sceTinyTakesPath as its argument 1.*,
  *The code shows at least 2 arguments. Nothing shows the most it takes.*), and where it is seen:
  the module and the address of the instruction, a FreeBSD page and its tree, or the call sites in
  other modules, each by its module, the function it lies in and the address of the call
  (*libSceTinyCaller.sprx fn_20, 0x35*), a corpus's with the corpus first, the first three named
  and the rest counted. A place in the function's own code or a FreeBSD page is a link:
  clicking it scrolls the C to the line that instruction is on and selects it, or opens FreeBSD's
  page in the evidence's place. What the fact rests on in full (the method, its assumptions) is on
  the entry's hover. On an argument's step only that argument's facts are shown. The returns step
  says, after what last wrote the return register, how the callers use the result: the call sites
  a run followed to their first use of it, in the system modules and each corpus, counted by what
  they do (*2 call sites, in system modules, read the result as 32 bits; none sign-
  or zero-extends it, none uses it as an address.*), each site named where it is
  seen, or *No call site reached shows how the result is used.* A read is the width that caller
  uses: it bounds the return from below and never gives its type, which the hover says with the
  method. Then the values the result takes, read from the code: the constants the
  function's ways out leave, each seen where its code sets it, the ways out that leave none with
  why, and the constants the callers compare the result with, each seen at the compare (*The code
  returns -22 or 0. 1 call site, in cusa-99999, compares the result with -22.*); the hover lists
  every way out and every site's compares with their jumps, and the methods. These are values and
  where they occur, never what they mean; **A type of its own…** proposes them as its rows, each
  place a value is seen a source for it ([steps](steps.md#a-type-of-its-own)). A FreeBSD page that agrees with the measurement shows the prototype it declares, and a
  second page with the same one says *The same names and types.*; the ready step
  says it is a judgement, then how many values come from each kind of source with the steps that
  hold them (*2 values were read from the code.*, *name, returns*), then either *No measurement
  is pending and nothing conflicts.* or how much is settled and each part still open with what
  could settle it. A name proposed for an argument and not picked stays, marked **not chosen**.
  Several places are listed one under another, the first few named and the rest counted; a call
  site in the function's own image is a link that reads its caller as a call followed is. A
  console run's log, a site in another module that is not open and a corpus's site are said,
  not linked. The header's own lines are never repeated here: they are the result's.

The column shows nothing else: the facts of the code open from their line over the C, and what
the token selected rests on is under the C ([The code](code.md)).

Selecting another step or another token changes the entries. Only what bears on the step is
shown; the rest opens with the step it bears on: *Only what bears on this step. Click an entry to
jump to its line or page.*
