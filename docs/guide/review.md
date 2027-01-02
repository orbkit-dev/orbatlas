# Reviewing a pull request

Changes to the data come as pull requests. orbatlas reviews one for you: it shows what the pull
request changes, entry by entry, and checks it here, on your machine, with your store. You review each function, return it with a comment or mark it OK, then merge the batch when
every function and check passes. Reading a review changes no data files. Merging is an explicit
action with a confirmation.

What a pull request holds is data. orbatlas reads it with the same readers the check uses and checks
it with its own code. It never runs anything from the pull request: no script, no hook, no build.

## Starting a review

**Review** in the top bar, then **Review a pull request** (or **Review another…**) in its queue
column, asks which pull request to review, in place. **Review a pull request…** in the palette and **Review
what changed…** in [Project](project.md) ask the same. It takes:

- a **number**: pull request `<n>` of the project's `origin` (`git fetch origin pull/<n>/head`);
- a **branch** or a **commit** of the project's own repository;
- the **path of another clone**: its `HEAD`.

`orbatlas --review <pr>` starts the same review once the window is up.

What you saved and did not commit is reviewed by **Review what I changed**: [below](#reviewing-what-you-changed-and-committing-it).

The pull request is fetched into a repository of its own under `~/.cache/orbatlas-review/`, and
compared from its base, a merge base:

- a pull request by its **number**: with the branch it is to be merged into, as GitHub says it
  (asked with `gh`), fetched from `origin`. It does not matter which branch your project is on;
- a **branch**, a **commit** or a **clone's path**: with your project's `HEAD`. Be on the branch it
  is to be merged into.

The pull request's card and the summary say what it is compared with. Each side, the base and the
pull request, is written out there as plain files, and nothing is for the commits between them,
however many. Your working tree is only read (its `HEAD` and its `origin`): nothing in it changes.
A symbolic link, a submodule or a path that leaves the side's directory is never written, and the
review says so.

The review runs as a [job](jobs.md), in its row under the pull request (*Reviewing pr/name…*), with
**Cancel**. As soon as what the pull request changes is read, Review opens it, and you can read its
functions and mark them while the checks still run. Until they end, the verdict is **Checking**,
which names the checks that have not ended, a function whose open items are not counted yet says
*open items not read yet*, and nothing can be merged. The next unread function is read while you read
this one, so it opens at once.

**Cancel** then leaves the pull request open: you can go on reading, and review it again for the rest.
Before every check has ended it has **No verdict** and cannot be merged. After that only open items
are still being read: the verdict stays, and *Open items not all read* says that a function without a
count may have some. Starting another review ends the one being checked, and so does a pull request
that got new commits meanwhile.

The other **open pull requests** are listed as soon as the host names them, each with its title and
branches. Their functions are read afterwards, one pull request at a time and not while a review is
made; until then a pull request says *functions not read yet*. You can start its review without
waiting for them.

When the C of a side could not be read, for example because the decompiler took too long, the function
says that the C before or after *is not known*, and compares nothing. Leave the function and open it
again to have it read again.
Its open items cannot be counted then either, so the review says
*Open items not all read*: review the pull request again to have them counted.

## The verdict and the checks

![A pull request that adds a conflict: rejected, why, and the files it would stop being written](img/review.png)

On the right is the **verdict**, for the whole pull request: **Accept** when every check passes,
**Reject** when one does not, with what that pull request does in a sentence and how many checks
pass. **Copy the summary** copies the verdict, each check and a note for each change as text, ready
to paste where you answer the pull request. A pull request that changes no file is neither: the
verdict is **Nothing to review**, with why (it is already in the branch it merges into, your project
is on its own branch, or its commits undo one another), and no check is run.

The checks, each passing or failing, with what it found in a line:

- **Files**: every file the pull request changes. A symbolic link or a submodule fails: data is
  plain files.
- **Conflicts**: the check before and after, over every library whose names/, annotations/ or
  measured/ the pull request changes; annotations/ held to its image, sets/ resolved. A conflict it
  adds fails (a name that does not hash to a measured NID, a source outside the rules, a global's
  type of another size than [the image gives it](globals.md#what-is-it)), and so does a file that
  does not read. A conflict it removes is counted as gone.
- **Generated result**: include/ and man/ generated from each side, file by file. The generator
  refusing the pull request's names fails, and the files it would stop being written are listed.
- **Measurements**: when the pull request changes measured/ (beside what the console's runs give),
  every file of it is made again from **your store** (`atlas-cli measure --all --check` over the
  pull request) and must be the same, byte for byte. A firmware or a corpus your store lacks, or a
  measured/ made by other measuring code, cannot be verified here, which fails the verdict.
- **Console runs**: a console run the pull request adds comes as its cut klog with its record.
  Neither may hold a user id unmasked (the cut writes it as `<user>`, [klog-cut.md](../klog-cut.md)),
  and measured/<platform>/hardware must be what `ingest-klog` gives the runs. The raw capture the klog was cut
  from is the owner's, is never published and is not in the pull request, so the klog is held to the
  cut's rule, not to its capture. Where a record reads numbers beside what a person did or saw, the
  check shows the log's own lines behind each of them: read whether two lines under one name are of one
  thing, and what the lines say that no number is read from.

A rejected pull request says **why it fails** under the checks: for a name that is not measured,
the NID it hashes to, the three things that may be true and the fix of each (all three are in the
summary you copy); **show the checker's own message** gives the check's own words. An accepted one
says there is **nothing for you to fix**, with the sources its changes keep.

## Reviewing one function

The pull request card on the left says what the pull request is, its images, files and functions,
and how far the review has got: a bar and coloured counts of **ok**, **returned** and **unread**
functions, then whether every check passes. Under **Functions** each row has its decision's dot
and its new name, the old function identity and image below it, what it changes (name, prototype,
counts of locals, globals and structures) and how many items it leaves open. The open count is
unknown when the reading could not be opened, and *not read yet* while the review still counts them.
Click a function, or use **J / K** for next /
previous and **N** for next unread. Changes that do not belong to a listed function are listed
under **Not tied to one function**.

![A function review: the heading, the choices, what is left open, the C, and the decision bar](img/review-function.png)

The heading shows the old name struck through and the new one, then one line of where the
function is (its library, image, whether it is exported, an internal function's address) and who
chose its name and the rest, as chips. The commit and the choosing model, with any earlier models
it was escalated from, come next: the model is named here once. Where C is available, the
prototype before and after are on their red and green rows.

**Choices** is one table: the function's name, return and arguments, then locals, globals and
structures. An argument's, a local's or a global's name and type share one row, as its declaration
before and after. **Before** is the base's stored value; where the base stores none it is the base
decompiler's guess (its `fn_` name, `param_N`, the type it declares), in a fainter colour. Fields
that only key an entry (its address, the function a local is of, the parameter count its argument
rows already show) are not listed. A submission can also change a function it calls: that
function's rows come after the reviewed one's in their group and say which function they are of.
The evidence column gives each source's address and
instruction; its whole words, the model and the image included, are on hover. **By** says whether
a model, you, a measurement or FreeBSD chose it. A choice with no source says so. Supplied naming
warnings and suggestions sit under the after value. Measured-shape warnings are not available yet.

![A function review over tiny's pull request](img/review-change.png)

Click a choice to select it and show its identifier and evidence line in the code; **Recorded
sources** under the table shows the row's sources as recorded, its name's and its type's, before
and after. The C, scrolled to, fills the column.

![A local's row selected: the C fills the column, its evidence line marked](img/review-function-code.png)

**Left open** is one list: each item, its reason and the address and instruction it was read at;
a reason the pull request changed says what it was, and one of another function names that
function. Acceptance keeps those items open. When the C changes, the decompiler may number its
variables again; a reason then follows its variable, and the review shows one row, *renamed, same
reason · was iVar1*, instead of a reason removed and another added.

The result comes after the function's own sections. **C** opens **After** by default: the complete
C from the pull request, in a pane that fills the rest of the column (scrolled to, the whole
column) and scrolls by itself, with renamed identifiers underlined and evidence lines marked.
Click a linked identifier to return to its choice. **Before** shows the base C. **Diff** uses the
existing before/after alignment and omits unchanged lines. Large changed sections are folded with
a line count and a button to show them. These may include the decompiler's re-rendering after a
type change; the current comparison does not prove which lines changed in meaning. Every changed
line remains available by expanding the fold. A long line scrolls sideways. Missing C says why it
could not be shown.

**Header** and **Manual page**, beside **C**, show the generated result as a difference. Files or
entries with no function use those result views directly, above them. When generation fails, the
result names what the pull request adds and what would stop being generated.

The decision bar is one row at the bottom of the centre while the function scrolls: the comment
for the model, **Mark ok (O)**, which keeps an OK for this function at this commit, **Return
(R)**, which returns it with the comment and needs one, **Unread**, which removes the current
decision, and **Next unread (N)**, which moves on without changing a decision. Shortcuts do not run
while typing in a field. Earlier decisions remain under **Review history**. Once every function is
OK and the checks pass, **Merge pull request** asks for confirmation before accepting the batch. If the
pull request was given another branch to merge into since the review, or its base moved, the merge
is refused: review it again. New commits on that branch alone do not ask for that.

On the right, the verdict box holds the checks, each with its mark, and the naming rule's warnings
for the function open, then merging and **Copy the summary**. **Who calls it**, **It calls** and
**Globals it touches** follow. Callers are measured on the function's own platform and firmware,
whichever your project is open on, and named as the pull request names them. Measured global
accesses are labelled as measurements in your project; outgoing calls and the globals' choices come from the PR's after C and choices.
Missing context is reported rather than inferred.

# Reviewing what you changed, and committing it

Naming can go on for days before a commit. **Review what I changed** reviews what you saved and did
not commit yet: in Review's queue, in [Project](project.md), and in the palette. It is the same
review as a pull request's, its two sides your project's `HEAD` and your working tree: the files
you saved, which is what a commit would hold. The window's unsaved edits are not in it; the queue
counts them and names each (*1 unsaved edit is not in it. Save it, then review again.*).

The working tree is read, never written: git takes no lock of its own there and runs no hook.
What it reads is every tracked file you changed and every file git does not track under names/,
annotations/, sets/, measured/ and external/ (one `.gitignore` ignores is not read); a file not
tracked anywhere else is yours and is left out. `HEAD` and your files are laid out under
`~/.cache/orbatlas-review/` as a pull request's sides are, each file of `HEAD` linked rather than
copied.

![What I changed: ready to commit, its checks, what it changes by library, and the commit](img/review-mine.png)

The checks are the pull request's (files, conflicts before and after, include/ and man/ generated
from each side file by file, measured/ made again from your store when you changed it, the
console's runs), and so is the list of changes, each opened as a pull request's is. The verdict
says **Ready to commit** when every check passes, **Not ready to commit** when one does not, and
**Nothing to commit** when no file of the data differs from `HEAD`.

**By library** counts what your files change, a row per platform and library (`PS4 ·
libkernel`): the entries **named** (added, or a name given), **retyped**, **made ready**, **taken
across** from the other platform (`from:`), and the entries of annotations/ **annotated**. Files of
no one library (sets/, external/, orbatlas.toml) are listed under it.

**Copy the summary** copies a commit message: its first line short (`data: libkernel: 12 named, 3
retyped`), then a paragraph per library naming each entry.

## Commit

Under the verdict is **Commit**: **One commit** of every file, or **One per library** (each
library's files with its own message, the files of no one library last). Each message is the
summary's, and you can change it before committing. **Commit** runs as a [job](jobs.md), in its
row. git commits in your project as you: your name and email, your configuration, your hooks
(a hook that refuses the commit refuses it, and the row says why). Nothing is added to the
message, no line of any tool. Only the files the review read are committed: whatever else you
staged stays staged, and your own files are left alone.

A commit is refused, and nothing is committed, when:

- a check fails;
- a file outside names/, annotations/, sets/, measured/, external/ and orbatlas.toml is changed:
  the review names those files under **Files outside the data** and leaves them as they are;
  commit them yourself, or put them back, then review again;
- `HEAD` moved, or one of the files changed, since the review: review again;
- the review was committed from already.

![The commit made, in the review](img/review-committed.png)

Once made, the review shows each commit (its commit, its first line, how many files). Review what
I changed again for what you change next.
