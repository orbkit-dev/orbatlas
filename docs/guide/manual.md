# The manual and FreeBSD's page

## The manual page

For a documentation step (the description, the errors, see also) the material column is the
function's **manual page**, as it will be generated, section by section: NAME, SYNOPSIS,
DESCRIPTION, RETURN VALUES, ERRORS and SEE ALSO, each saying where it stands (*✓ filled*, *not
yet*, *✓ from the prototype*, *waits for argument 2*). The sections the step fills are outlined,
*fill this now*, and filled in place. For the other steps the material is the code; **C**,
**Assembly**, **Both** and **Manual page** in the column's head choose another for the step shown,
until the step changes.

![sceTinyTakesPath's description step: the manual page, the paragraph of FreeBSD's page to pull ticked](img/window.png)

- **DESCRIPTION**: where a FreeBSD page is matched to the function, its paragraphs are offered to
  pull, each ticked; a paragraph naming an argument the function lacks is left out, and says why.
  Tick or untick them, and the step card proposes what is ticked (*Paragraphs 1 to 4 of FreeBSD's
  DESCRIPTION*): **Enter** pulls it, one edit. Or write your own under them.
- **RETURN VALUES**: what the code says the function returns, written by the tool, and your own
  under it. FreeBSD's is not offered where Sony's function changes the value.
- **ERRORS**: for a function inherited from FreeBSD (an errno-wrapper, which returns `0x80020000 |
  errno`), FreeBSD's list of errors, each as the value a caller gets back (*EINVAL 0x80020016*),
  ticked; the step card pulls what is ticked. An error of your own is added with a source. For any
  other function nothing is proposed: what it returns is yours to name.
- **SEE ALSO**: the pages listed, ticked, and those proposed, a tick away, each with why: the
  FreeBSD page matched to the function; a declared function whose name shares a start with this
  one's, up to a word boundary and longer than the start most of the library's names share, so
  never the prefix every function of the library has; a declared function some caller calls with
  this one, that caller named, of those they share the one that calls the fewest of the library's
  functions (on sceTinyTakesMode, sceTinyTakesBuffer, *called with it by system/libSceTiny.sprx
  fn_640*). **Add the page** adds one typed.

![sceTinyErrnoWrapper's errors step: its errors as the values it returns](img/errors.png)

Once a section is pulled, a tick is an edit of its own. A tick or an addition the project refuses
says why under the section, and nothing changes. The result column shows the page as orbsdk gets
it; [What is generated](generated.md) says how its errors are named.

## FreeBSD's page

**FreeBSD's page for this function**, in the palette, opens the FreeBSD page matched for the function in the evidence column's
place: a reference, never edited. Its head says the tree it is read from and how it matches the
function; under it, each of its sections with what the function's page takes of it (*1 pulled*,
*not offered: Sony's differ*, *yours comes from the prototype*, *never pulled*). The section the
current step may pull from is outlined, with its button (**Pull into ERRORS**). A click on a
section reads it in place. **Copy the page** copies its text; **Back to the evidence** puts the
evidence back.

![FreeBSD's page for sceTinyErrnoWrapper, its ERRORS for the step to pull](img/freebsd.png)

Where no page matches, it says so, and offers two ways on: write the sections yourself on the
manual page (**Open the manual page**), or point at a page you know fits in part: type it and
**Use it**, with how you know it. It is then the function's page, chosen by you, not matched.

![No FreeBSD page matches sceTinyTakesMode: the two ways on](img/freebsd-none.png)

A page an [evidence](evidence.md) entry leads to is read in the same place: its links are followed
inside the view, and **← back** returns. The text is selected across paragraphs and copied as it
is shown.
