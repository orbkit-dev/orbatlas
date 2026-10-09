# The evidence

The evidence is Functions' right-hand column. It shows what the current subject rests on, and is
not drawn while the queue is open, nor while a panel that edits stands in its place. It never shows a
conclusion without the measurement or the source behind it.

![sceTinyTakesPath's name step selected: its declaration's source, and the evidence for the step](img/evidence.png)

From top to bottom:

- **Evidence**, *for this step:* the step the card of [Steps](steps.md) shows, then one entry per
  line of what bears on it, each saying who says so (**measured**, **FreeBSD**, **you**) and what
  kind of evidence it is, then what; all it rests on is on its hover:
  - **Findings**: what was measured and how, each with the firmware it was measured on (for
    example, a call before another in the system modules' callers, or a parameter read before it
    is written);
  - **FreeBSD's page**, *a reference, never copied*: the page matched for the function, and
    whether it agrees with the measurement in shape.

- **Facts of its code**: every fact the one line over the C sums up ([The code](code.md)), each
  going to the line it is seen on, or reading the function it names as a call followed is;
- under a line, **the function**: where its prototype comes from, marked as in the declaration (●
  yours: goes to the header; ○ not named yet: the decompiler's guess, and why nothing better is
  known), the precise words on its hover; and **the token** selected in the C: what its name or
  value rests on, or *select a token of the C*.

Selecting another step or another token changes the entries. Only what bears on the step is
shown; the rest opens with the step it bears on.
