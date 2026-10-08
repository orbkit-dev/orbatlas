# The steps

The Steps tab is behind Manual on the right. **View > Steps** brings it to the front. It shows
what is known about the selected function, and what is still left to decide, one step at a time.

![sceTinyPassesSecond's steps: its name proposed by ps4libdoc, with Take on the row](img/steps-take.png)

## The declaration

At the top is the function's declaration as its names entry writes it. A mark before each part
says what that part rests on:

| mark | |
|---|---|
| ◐ measured | a measurement gives it |
| ● sourced | a person chose it, with a source |
| × unsourced | a person chose it, with no source |
| ○ unknown | nothing gives it yet |

Under it is the declaration the header carries, by the generator's own code: `= header: ...` where
it is the one above, `≠ header: ...` where it is not, with why. A list that waits for the exact
argument count is the usual reason: the header then claims nothing of the arguments, `f()` in C and `f(...)` in C++,
until the list is settled.

Under the declaration are its library, NID and address, what is known of its name, and its sources
as chips. **Copy** copies the declaration (also **Edit > Copy the declaration**). **Header** opens
the header block, the comment the generated header carries for this declaration (also
**View > The header block**).

## The steps

Next comes the function's name, its group (your move, later, ready…), `N of M steps` and its
progress. Below that is one row per step: the name, the return type, the argument count, each
argument (**argument 1**, **argument 2**, …, counted from 1), the description, the errors, the
see-also list, and **ready** last. Each row starts with a mark:

| mark | |
|---|---|
| ✓ | done |
| ▸ | the step shown below (the current one, or the one you clicked) |
| ○ | to do |
| ◐ | waiting: a measurement can still settle it (a console run, a new corpus) |
| × | done, but with no source |

Under each row is what the step needs, and what settles it, in plain words; the precise terms
(the measured bounds of an argument count, say) are on its hover. A step nothing known can settle
is to do, not waiting, and says what a person can do about it.

## Take

When a step has a best proposal whose source is enough to settle it (above, ps4libdoc's name, which
hashes to the function's NID), its row has a **Take** button. One click is one edit and one undo
step. Take writes the proposal for the header (into names/) with its source, and moves the
selection to the next open step. A step with nothing to take has no Take button.

When you take an argument's name or type on a function whose names entry does not list that
argument yet, Take adds the arguments up to it, within the measured argument count. A Take that
would be refused is never offered.

## Fill in, and Evidence for it

![The name step's Fill in: Take, and the name field opened by change](img/steps-fill-in.png)

Under the steps are two tabs for the step shown: **Fill in** and **Evidence for it**.

- **Fill in** has the step's fields. Each field shows its value and **change**, which opens it for
  typing. The proposals for the step are listed with their sources, each with its own Take. A
  field is set with its source. The **source** line says what the choice rests on (the code you
  read at an address, a FreeBSD page, a person's reasoning) and **change** picks another. A value
  the measurement refuses is refused under its field, with the reason, and says that nothing
  changed and nothing was saved. For instance, a name that does not hash to the NID is refused.
  The argument count step offers the counts the code leaves open (`2 = the least the code shows`,
  `3 = the most the code allows`). A count chosen with every parameter typed, with a source, as an
  integer or a pointer also settles how many float and stack arguments there are, so the header
  declares the list. The description step can pull a FreeBSD page's sections, paragraph by
  paragraph.
- **Evidence for it** shows only what bears on this step. The rest opens with the step it bears on.
  The [Evidence](evidence.md) tab shows the same blocks for the step selected.

**Go > Next step** and **Go > Previous step** move through the steps. **View > Fill in the step**
and **View > Evidence for the step** switch the tabs.

## Ready

The ready step marks the entry as saying what it can. It is refused, with why, while the header
declares the function with unspecified arguments; `atlas-cli check` reports such a mark as
`ready-but-unspecified`, a fault. What a ready entry still misses is listed and does not fail.
