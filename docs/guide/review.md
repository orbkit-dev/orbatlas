# Reviewing a pull request

Changes to the data come as pull requests. orbatlas reviews one for you: it shows what the pull
request changes, entry by entry, and checks it here, on your machine, with your store. You then
take the whole pull request or leave it. The review is a summary for you: nothing is sent to
GitHub or anywhere else, and the top bar says so (*read only: nothing is run, nothing is sent*).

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

The pull request is fetched into a repository of its own under `~/.cache/orbatlas-review/`. Its
base is the merge base of the pull request and your project's `HEAD`. Each side, the base and the
pull request, is written out there as plain files. Your working tree is only read (its `HEAD` and
its `origin`): nothing in it changes. A symbolic link, a submodule or a path that leaves the side's
directory is never written, and the review says so.

The review runs as a [job](jobs.md), in its row under the pull request (*Reviewing pr/name…*), with
**Cancel**. When it ends, Review shows it.

## The verdict and the checks

![A pull request that adds a conflict: rejected, why, and the files it would stop being written](img/review.png)

On the right is the **verdict**, for the whole pull request: **Accept** when every check passes,
**Reject** when one does not, with what that pull request does in a sentence and how many checks
pass. **Copy the summary** copies the verdict, each check and a note for each change as text, ready
to paste where you answer the pull request.

The checks, each passing or failing, with what it found in a line:

- **Files**: every file the pull request changes. A symbolic link or a submodule fails: data is
  plain files.
- **Conflicts**: the check before and after, over every library whose names/, annotations/ or
  measured/ the pull request changes; annotations/ held to its image, sets/ resolved. A conflict it
  adds fails (a name that does not hash to a measured NID, a source outside the rules), and so does
  a file that does not read. A conflict it removes is counted as gone.
- **Generated result**: include/ and man/ generated from each side, file by file. The generator
  refusing the pull request's names fails, and the files it would stop being written are listed.
- **Measurements**: when the pull request changes measured/ (beside what the console's runs give),
  every file of it is made again from **your store** (`atlas-cli measure --all --check` over the
  pull request) and must be the same, byte for byte. A firmware or a corpus your store lacks, or a
  measured/ made by other measuring code, cannot be verified here, which fails the verdict.
- **Console runs**: a console run the pull request adds comes as its cut klog with its record.
  Neither may hold a user id unmasked (the cut writes it as `<user>`, [klog-cut.md](../klog-cut.md)),
  and measured/ps4/hardware must be what `ingest-klog` gives the runs. The raw capture the klog was cut
  from is the owner's, is never published and is not in the pull request, so the klog is held to the
  cut's rule, not to its capture.

A rejected pull request says **why it fails** under the checks: for a name that is not measured,
the NID it hashes to, the three things that may be true and the fix of each (all three are in the
summary you copy); **show the checker's own message** gives the check's own words. An accepted one
says there is **nothing for you to fix**, with the sources its changes keep.

## What it changes

In the queue, under the pull request, its changes are listed by what they do to a function, a
structure or a constant, not by the lines of the YAML file: each entry's name, its library, the
file it is in and what it does (`names · argument 1 renamed: path → src`, `annotations ps4 11.00 ·
global added`, `names · added · not in the measurements`). The base and the head it is held to are
named above them. A file the pull request adds or removes whole is one row of its own (*a new
file*), followed by what it holds; a file's own keys (`schema`, `library`, `image`) are no entries,
and are said only where they change (*the file's schema: … → …*). A name too long for the column
is cut short, the whole of it shown when you point at it, and its library goes under it.

![A change: what it does to the C, as the lines that differ](img/review-change.png)

Click a change to show what it does to the result, in the middle:

- **Header**: the library's headers as each side generates them, the lines that differ;
- **Manual page**: the function's manual page, shown as the source the page is built from;
- **C**: the function's C as decomp gives it with each side's annotations, the lines that differ.

Each is shown as a difference: a line the pull request removes starts with `-`, one it adds with
`+`, and the lines around each change are shown as they are; a line naming how many are left out
marks what is skipped. When a part is the same on both sides, a note says so. A line longer than
the view scrolls sideways. Where the generator stops writing the library, the middle shows instead
what the pull request adds and the files it would stop being written.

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
says **Ready to commit** when every check passes, **Not ready to commit** when one does not.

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
