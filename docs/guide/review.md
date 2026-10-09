# Reviewing a pull request

Changes to the data come as pull requests. orbatlas reviews one for you: it shows what the pull
request changes, entry by entry, and checks it here, on your machine, with your store. You then
take the whole pull request or leave it. The review is a summary for you: nothing is sent to
GitHub or anywhere else.

What a pull request holds is data. orbatlas reads it with the same readers the check uses and checks
it with its own code. It never runs anything from the pull request: no script, no hook, no build.

## Starting a review

**File > Review pull request…** asks which pull request to review:

- a **number**: pull request `<n>` of the project's `origin` (`git fetch origin pull/<n>/head`);
- a **branch** or a **commit** of the project's own repository;
- the **path of another clone**: its `HEAD`.

`orbatlas --review <pr>` starts the same review once the window is up.

The pull request is fetched into a repository of its own under `~/.cache/orbatlas-review/`. Its
base is the merge base of the pull request and your project's `HEAD`. Each side, the base and the
pull request, is written out there as plain files. Your working tree is only read (its `HEAD` and
its `origin`): nothing in it changes. A symbolic link, a submodule or a path that leaves the side's
directory is never written, and the review says so.

The review runs as a [job](jobs.md), with its progress and **Cancel**. When it ends, the **Review**
workspace opens. **Review** in the top bar (or **View > Review**) opens it again later.

## The verdict and the checks

![A pull request that adds a conflict: rejected, its failing checks open](img/review.png)

At the top is the **verdict**, for the whole pull request: **accept** when every check passes,
**reject** with the checks that do not. **Copy summary** copies the verdict, each check and a note
for each change as text, ready to paste where you answer the pull request.

The checks:

- **files**: every file the pull request changes. A symbolic link or a submodule fails: data is
  plain files.
- **check**: the check before and after, over every library whose names/, annotations/ or measured/
  the pull request changes; annotations/ held to its image, sets/ resolved. A conflict it adds
  fails (a name that does not hash to a measured NID, a source outside the rules), and so does a
  file that does not read. A conflict it removes is listed as gone. The window says the checks in
  plain words (`no new conflict`); the files keep their names (names/, annotations/).
- **generated**: include/ and man/ generated from each side, file by file. The generator refusing
  the pull request's names fails.
- **measured**: when the pull request changes measured/ (beside what the console's runs give), every
  file of it is made again from **your store** (`atlas-cli measure --all --check` over the pull
  request) and must be the same, byte for byte. A firmware or a corpus your store lacks, or a
  measured/ made by other measuring code, shows **cannot verify**, which fails the verdict.
- **hardware**: a console run the pull request adds comes as its cut klog with its record. Neither may
  hold a user id unmasked (the cut writes it as `<user>`, [klog-cut.md](../klog-cut.md)), and
  measured/hardware must be what `ingest-klog` gives the runs. The raw capture the klog was cut from
  is the owner's, is never published and is not in the pull request, so the klog is held to the
  cut's rule, not to its capture.

## The changes

Below the checks, the changes are listed library by library: each function (its name, parameters,
return, doc, see also, ready, …), structure, constant set, binding, object, internal function,
image structure, global and local, and each set of functions. Each row says whether the entry is
added, removed or changed, and each part that changed, before → after.

![A change opened: what it changes in its header, its manual page and its C](img/review-change.png)

Click a change to open it. Its sources are listed under it, and below the list you see what the
change does to:

- **Header**: the library's headers as each side generates them, the lines that differ;
- **Manual**: the function's manual page (mdoc), the lines that differ;
- **C**: the function's C as decomp gives it with each side's annotations, the lines that differ.

Each is shown as a unified diff: a line the pull request removes starts with `-`, one it adds with
`+`, and the three lines around each change are shown as they are; a line starting with `@@`
marks what is left out (in the header, it also names the file). When a part is the same on both sides, a note says so. A line longer than
the view scrolls sideways.

Click the change again to close it.
