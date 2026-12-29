# The steps

The steps are Functions' result column, between the material and the evidence (**The step and the result**, in the
palette, shows them). They show the result of the work on the selected function, the one step that moves it
forward, and every step.

![sceTinyPassesSecond: its result, and the next step, its name proposed by ps4libdoc](img/steps-take.png)

## The result

At the top is **the result**: exactly what the generator writes of the function now, unsaved edits
included. For the name, the return type, the argument count and the arguments it is the function's
lines of its library's header; for the description, the errors and see also it is the function's
manual page as `atlas-cli manuals` writes it, shown as the **Manual page** view renders it (the
page's text, not its mdoc), the sections the step does not write folded.
**The header in the result**, in the palette, shows the header whatever the step.

A line the last edit made here changed is marked green, a line the step now asked will change is
marked amber. The C++ spelling of a declaration with unspecified arguments, `f(...)`, is folded
into one line, which says how many lines it stands for and that all of them are in the file.

Under the lines is the status: **Matches everything you entered**, or what the header leaves out
and why. Where ready is refused for what the header leaves out, the status says it in the ready
card's words, from the same verdict: it never says the header matches while ready is refused. A
list that waits for the exact argument count is the usual reason (*Argument 1 (int32_t mode) is
not in the header, so it says less than you entered. The argument list is left out until the
argument count is settled.*): the header then claims nothing of the arguments, `f()` in C and
`f(...)` in C++, until the count is settled. A function the header does not declare
says why (*Not declared until it has a name.*). While the next step's answer is tried (the
after-preview below), a line under the status says **The change is checked when you apply it.**:
the status is the result's as it is now, and the check of the change comes with Apply.

## The next step

Under the result is the confirmation of the last edit, with **Undo**, and under it **the next
step**, one card: a question in plain words, the proposal if there is one, why in one or two
sentences (*FreeBSD declares it this way, and the code hands argument 2 to sceTinyTakesPath as its
argument 1.*), and who says so and from where (**measured**: the tool read it from the code;
**FreeBSD**: taken from its page or header, *rename(2), FreeBSD 11*; **you**: your own reading).
Where nothing is proposed the card says why in its place (*No FreeBSD page names it, and the code
hands it to no function that does.*), and what the code shows of an argument is under its fields
(*measured the code uses 8 bytes of it, as a pointer*). Before you accept it, the card shows what the result gets after this answer:
the lines it takes away and puts in. For the manual page these are lines of the page as it reads,
before and after, so only what the page shows changes; where the answer would leave no page
written, the card says so and why.

**Enter**, or the card's green button, accepts the proposal: one edit and one undo step, written
for the header (into names/) with its source. The card then moves to the next step. **Skip for
now** leaves the step for later; a skipped step stays in the list.

Under the proposal you can type your own: a name, a type, a count, a text. What you type is set
with a source, and the card says which: the source already on the function is picked for you, and
**change** opens the source panel, floating over the columns, to pick another (see below). The button
stays grey until what you typed can be written, and says what is missing. Where two sources disagree, both are
shown and one is recommended, with why where the sources say (a manual page over the kernel's
table: callers are promised the page); pick one, and the button takes the one picked. Where the function already holds one of them, with
its source, that one is picked and said held (*it holds this already, with its sources*), with the
source it holds; picking the other takes it. The one you did not pick stays in the evidence, marked
*not chosen*.

The **source panel** (*How do you know …?*) opens in the floating window over the columns (see
[the screen](README.md)), whichever step, panel or page it was opened from: the code, Both and the
call sites stay usable under it, so a line selected or cited from them is what it reads. Each kind of source is a card that says who says
so: **FreeBSD** (a page, or a line of one), **you** (the line selected in the code, or an address
typed) or **measured** (a console run, a string in Sony's image, a call site, where an argument
goes, a measured fact). The card chosen shows what is already on the function first, with what each
backs, then a new one of its kind. While the line selected in the code is the reading, selecting
another line takes its address. A line of a title's or Sony's application (a corpus caller opened from
**Call sites**) is read in that corpus's image, and the card says so ([Call sites](code.md#call-sites)).
The call-site card lists every call site of the function, a corpus's with its corpus. **It backs** ticks the other parts the same source backs, and
**Will be recorded as** says what the check makes of the pick, its *names/* line on request; a
pick refused is said beside the field it is about. **Use this source** (Enter) keeps the pick for
the edit, **Cancel** (Esc) drops it; while the panel is open the edit waits for one of the two.

A function known only by its NID asks for its name first: a name is right when its hash equals the
NID, so the hash is its proof and it takes no other source. Every other step waits for the name.
Its name is proposed from a list of names where one hashes to the NID: ps4libdoc's first, then
ps5rs's (*ps5rs at 6122a08e05be, its hash is this NID*), then sce_symbols' (*sce_symbols at fe2cc2948e01, its hash is this NID*). The queue shows
a function by ps4libdoc's or ps5rs's name before you take it, and its hover text says when the name
is ps5rs's. A name only sce_symbols gives is not declared until you take it: the queue lists the function by its NID, *no name yet*, and finds it
by the name proposed.
Where nothing proposes one, a name typed is checked on every letter: one that hashes to another
code says *Not this one: it hashes to a different code. Keep typing.*, and the button waits,
*needs a name that matches*; one that hashes to the NID says so, and the button sets it.

### The return type

The return type step rests on three measurements, all in its evidence ([The evidence](evidence.md)):
what last wrote the return register in the function's own code (*It returns a 32-bit value.*), and
how its callers use the result, counted over the call sites in the system modules and each corpus
(*2 call sites, in system modules, read the result as 32 bits; none sign- or zero-extends it,
none uses it as an address.*). and the values it takes, read from the code: the constants its ways out leave and those its
callers compare the result with (*The code returns -22 or 0.*). None gives the type: a write is an
instruction's width, a read the width one caller uses, a value one that occurs, so the type is a
FreeBSD page's or yours, with its source.

A type of another width than the measured one is refused. `void` is the exception: the write may be
no result (the stack protector loads its guard into the same register), so `void` is accepted with
**Code I read** as its source, as long as no measured caller reads the result. Where one does, the
refusal names its call site. A wider type is accepted on the same terms: the run took one path,
and another may return more (NULL on one, an address on the other). A narrower one is not. The header
says that such a type is a reading, not a measurement.

Where nothing measured the width at all, your type with its source settles the step: *It stands as your
choice, with its source; no measurement checks it.*

### A return type of a family of names

![The return type step: clockid, a family of names of the library, offered as a type](img/unsaved.png)

A family of names of the library is a type ([Constants](constants.md#a-family-is-a-type)), and the
return type step offers each one under the card: **It returns clockid**, how its values mix and the
type the header gives it (*typedef int32_t clockid;*), and **Type clockid**, which types its name
into the field for you. You give its source as for any type you type, and the button sets it. The
header then declares the function returning that type, and the code reads what it returns by the
family's names, as it reads an argument of that type.

### A type of its own

![The return type step's A type of its own…: the family panel bound to the return, each value with its own source](img/own-type.png)

Where what a function returns, or what an argument holds, is a family of values of its own (a
status, a mode), the return type step and an argument's step offer **A type of its own…** under
the card. **Make a type of its own** opens the [family panel](constants.md#the-family-panel) in
the floating window, bound to that return or argument: *For what sceTinyTakesPath returns*. Its
type is proposed from the width it is measured at (the width the return is established at, the
width the argument's register is used at), and the type rests on that measurement until you
give another source. You name the family, may give **your note on it**, and fill one row per
value: its value (`16`, `0x10`, `-1`), its name, **your note** if you have one, and **its
source**. A value's meaning is your reading or a source's: the code shows which values occur,
not what they mean.

![A type of its own… of a return whose values are measured: -22 and 0 proposed as rows, each place a value is seen a ready source](img/own-type-measured.png)

For a return, the panel opens with the values the code is seen to give it
([evidence](evidence.md): each constant a way out of the function's code leaves, and each one a
caller compares the result with), each value once and read at the type's width, each a row of its
own tagged **value measured**: *Measured: the values the code returns and its callers compare the
result with, each a row to name or drop.* Under such a row each place the value is seen is
proposed as its source, ready to take: **returned at libSceTiny.sprx, 0x494** (a reading of the
instruction that sets it, in the library's image) or **compared at cusa-99999 eboot.bin fn_c0,
0xe3** (a reading of the compare, in its caller's image, with its corpus), the same source citing
that line gives. A proposed row has no name until you give one, so it is refused at its name
until you name it or **drop this value**; nothing is named for you. The ways out that leave no
constant are said above the rows (*1 way out returns no constant: what a call returned.*), never
left out: their values are not known. An argument's step proposes no values.

Under each row the panel proposes its evidence: **Cite the line selected in the code** (a line of
the function's own code, or of a caller's in a caller corpus, cited with its corpus), and the
first call site of each source in [Call sites](code.md) (the function's own image, the other
libraries, each caller corpus); **another source…** opens the source panel for that row. Each row
is checked as you type: a value that is no number, that does not fit the type, or that is given
twice, a name that is no C identifier, a FreeBSD header's or given twice, and a value with no
source are refused at their row, and **Apply** waits until nothing is refused. Apply makes the
family, its values with their sources and notes, and sets the step's type to it, in one edit; the
step is done, and Undo takes all of it back. Your notes are shown on hover over the family's name
in the code and over each value in the family's evidence, as yours and never as a source.

### A refused edit

![A name that does not hash to the NID, refused in the card](img/steps-refused.png)

An edit the project refuses changes nothing, and the card says so where it happened: what you
typed stays in the field, the result above is unchanged, nothing was saved. The proposal, where
there is one, is offered as the fix beside it.

### An argument count and FreeBSD's list of system calls

For a function that makes a system call, FreeBSD's list may give more arguments than the code shows.
Sony uses some of the numbers for other calls, so where no other export confirms the number, that
count neither limits what you choose nor adds arguments to name. The card of the count and the
evidence say what the list gives, and where the code shows no argument the count is left empty.

### A function with a variable list

A function like `printf` takes a variable list after its fixed arguments. Where the names file
declares it so, the count's row reads *2, then a variable list*, only the fixed arguments have
steps, and the header writes `...` after them. There is no count to choose: a variable list has
none. The tool takes the declaration only for a function whose code saves the argument registers as
such a function does.

### A step the tool cannot finish

![sceTinyTakesMode's argument count: nothing can still measure its upper limit](img/steps-no-measurement.png)

A step never waits on something that cannot arrive. Where the tool cannot finish a step (an
argument count no caller and no measurement bounds), the card says so (*The code shows at least 1.
The tool cannot find the upper limit, because nothing in the store calls this function.*) and
offers ways on: settle it
yourself, as your own reading, marked so in the header (the card says what you read and where:
*You read the code at 0x610 and it uses one argument.*, the address of the line you cited); measure it on the console later (the run
command is not offered yet); or park it, which skips it for now.

![sceTinyDeviceSize: no argument in registers, at most 3 on the stack, settled as your reading](img/steps-stack-open.png)

The same holds where the callers bound the floating-point or the stack arguments only from above
(at most 3 on the stack, and nothing shows how many the function uses), even where they pass no
argument in registers: the count is not *measured*, it is yours, and its row reads open until you
settle it. The card says so (*The code shows no argument in use. Its callers bound how many
arguments reach it on the stack only from above, and nothing measures how many it uses.*), offers
the counts the bounds allow, the first typed in, and settles it as your reading: 0 so chosen
declares it `f(void)` (below).

A count above six is typed the same way: the first six integers and pointers are in registers and
the rest on the stack, each an argument with its own step. Floating-point arguments are not counted.
Where the callers bound the stack, a count past that is refused; where nothing measured it, the step
and the header say that the count rests on your source.

### Ready

![Ready blocked: the argument count was skipped](img/steps-not-ready.png)

The ready step marks the entry as saying what it can. It is proposed once every part of the
prototype (the name, the return type, the argument count, the arguments) is done. A skipped part of
the prototype blocks it, because the header would say less than the function takes, and the card
offers to go to it; a skipped description, errors or see also does not. The project refuses ready,
with why, while the header declares the function with unspecified arguments; `atlas-cli check`
reports such a mark as `ready-but-unspecified`.

An argument's step settles its name and type (and its class, width and values); the structure it
points to is not asked there. Where that structure's size or a field's name is still open (the
size of `struct stat`, which a console run that finds how far the function reads its input
settles), the argument's step is done and the ready card says what is still open: *Still open:
the size of the structure argument 2 points to.* The structure's size and fields are settled in
Structures.

![sceTinyStateGet, measured with no argument: its one button declares it (void)](img/steps-void.png)

A function that takes no argument is declared `(void)`, written `params: []` into names/. Where
the argument count is 0, measured so (no argument of any kind: the integer, floating-point and
stack ceilings each 0) or chosen 0 within the bounds,
and that empty list is all the header waits for, the card says *The argument count is 0, and the
header still claims nothing of the arguments.* and its one button is **It takes no argument:
declare it (void)**: one edit, after which the header writes `f(void)` and ready is taken.
Choosing 0 in the argument count step writes the empty list with the count, its source the
count's, and settles the float and the stack arguments too: your reading that it takes no argument
says none of any kind, so the header writes `f(void)` and ready is taken. A float or stack argument
the code was seen using refuses the 0, naming that measurement (*0 arguments contradicts the
measured float floor 1*). A function whose floor is above 0 is never offered it, and
`atlas-cli check` refuses a `params: []` written by hand below a floor (`fewer-than-the-floor`).
Taking away the last argument leaves no list, which claims nothing, unless the count is 0: then it
leaves `(void)`.

### Your note

![sceTinyTakesPath with a note of yours at the foot of its steps, and the note's mark on its row of the function list](img/function-note.png)

At the foot of the steps, at every step and on a ready function too, is **Your note**: a reminder
of your own about the function, such as *returns an error code: come back to it once constants
read as names*. **Write a note** (or **Edit the note**) opens a box of several lines; **Keep the
note** writes it, one edit that **Undo** takes back whole and **Save** saves with the rest, as the
entry's `note` in names/. Kept empty, it takes the note away. A note claims nothing and takes no
source: no header, manual page or site carries it, and it changes nothing of the steps, ready
included. Only a function with a name has an entry to write it on.

A function with a note carries a mark, ¶, at the right of its name in the function list, the
note's first line on its hover. The palette's **Functions with a note** lists every one in the
libraries of the platform you are on, ready ones included: its name, its library and the note's
first line, `ready` or `not ready` beside it. What you type narrows the list by name or by the
note's words, and **Enter** opens the function, in another library too.

![The palette's Functions with a note: sceTinyTakesPath, ready, and sceTinyTakesMode, not ready, each with its library and the note's first line](img/palette-notes.png)

`atlas-cli notes` lists the same from what is saved, on every platform the project holds: each
function's platform, library, name, ready or not, and its note whole (`--library <name>` for one
library, `--json` as an array).

### The errors of a function inherited from FreeBSD

A function measured as an errno-wrapper returns `0x80020000 | errno` where FreeBSD would set
`errno`. Its errors step proposes the ERRORS of the FreeBSD page matched to it, each error as the
value a caller gets back: *EINVAL* as `ORBIS_KERNEL_ERROR_EINVAL`, `0x80020016`, with FreeBSD's
text, on the manual page. **Enter** takes what is ticked there: every entry that names no argument
the function lacks, unless you untick some; once pulled, each is ticked one by one. The manual
page lists them under *On failure it returns one of these (orbis/kernel_error.h):* and says under
them whose they are, from which page, and that which of them the console returns is not measured
([What is generated](generated.md)). An error you add yourself to such a function must be one of
FreeBSD's. Another function matched to a FreeBSD page is proposed that page's ERRORS as FreeBSD
writes it, paragraph by paragraph; what Sony's own functions return is yours to name.

### Sony's names of the error codes it returns

Sony's own error codes have names in Sony's image: the shell's assembly in your store
(`Sce.Vsh.dll`, read as the code view reads it, [The code](code.md)). For each code the function
is measured to return (a way out of its code leaving the constant, [The evidence](evidence.md))
and each code its errors list holds with no name, the errors step and the return type step offer
the name under the card: **0x80FF0001 is SCE_TINY_ERROR_ONE**, where the code returns it or that
its errors list it, the enum and the assembly the name is read from, and **Accept
SCE_TINY_ERROR_ONE**. One click is one edit, which **Undo** takes back: the name is written on the
code's entry of the errors with its source, a name in Sony's image (the assembly, the platform and
firmware, the value and the enum); a code the list did not hold is added to it, with a reading of
the instruction that returns it. The header then defines the name as its value, once, and the
manual page lists the code by its name and value. Nothing is written until you take it, and only
the codes a function returns are ever offered: never Sony's whole table. A code named so already
says **Named so**. Where the other platform's image names the same value otherwise, the card says
so: each platform's header names it by its own image. `atlas-cli check` holds the name to your
store, and says it pending where it reads none.

## Every step

Under the card is **All steps**: the name, the return type, the argument count, each argument
(**argument 1**, **argument 2**, …, counted from 1), the description, the errors, see also, and
**ready** last. Each row says where the step stands, what it holds (the value itself:
*sceTinyTakesMode*, *int32_t*, *2*, *const char \*path*, *3 pages*, *yes*), and, done, who says so:

| mark | |
|---|---|
| ✓ | done |
| ▸ | the step the card shows, still to do (a done one shown keeps its ✓, its card headed "Step 2 of 7 · done") |
| ○ | to do |
| ↷ | skipped by you: a click goes back to it |
| ◐ | waiting: a measurement can still settle it (a console run, a new corpus) |
| × | written, but with no source: a save refuses it |

A click on a row shows its step in the card. **Next step** and **Previous step**, in the palette, move
through them. Under the card are the values callers pass an argument; for a
documentation step what may be pulled and typed is on the manual page, the material
([The manual and FreeBSD's page](manual.md)).

The steps you skip are yours: they are kept with the app's settings, never in the project.

## Naming an argument from the code

An argument of the function you are naming is named in one place, its step. Its menu in the C
accepts the step's proposal, or **Go to its step** (F2) shows the step; it never names the argument
on its own.
