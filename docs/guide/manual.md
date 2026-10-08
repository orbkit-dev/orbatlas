# The manual and FreeBSD's page

## Manual

The Manual tab, at the top right, shows the selected function's manual page.

![sceTinyTakesPath(3), generated from what goes to the header as it is now](img/window.png)

A page of section 3 that a generated header declares is generated as you look at it: it is the
page `atlas-cli manuals` would write from what goes to the header (names/) as it is now, your
unsaved edits included,
rendered by the pinned mandoc. Its head says so. When you name something, the page changes with
it. A function that no manual page is written for yet says so. Any other page is FreeBSD's.

- Links to other pages are followed inside the view, and **← back** returns.
- **Copy the page** copies its text. You can also select text across paragraphs and copy it as it
  is shown.

## FreeBSD's page

The FreeBSD's page tab, behind Manual, shows the FreeBSD page matched for the function, from the
pinned FreeBSD tree. The page is a reference: nothing on it reaches a header unless you pull it
there, section by section, through a step's Fill in ([Steps](steps.md)).

![FreeBSD's page matched for sceTinyTakesPath](img/freebsd.png)

The head names where the page comes from: the tree, its commit and the file. A function with no
matched page says *no FreeBSD page is matched for this function*. The [Evidence](evidence.md) tab
says whether the page agrees with the measurement.
