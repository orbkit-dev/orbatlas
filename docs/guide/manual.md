# The manual and FreeBSD's page

## Manual

**Manual page**, in the head of Functions' material column (beside **C** and **Assembly**), shows
the selected function's manual page in place of the code. The result column shows the page as
orbsdk gets it, for a documentation step ([Steps](steps.md)).

![sceTinyTakesPath(3) as orbsdk gets it, in the result, beside the C](img/window.png)

A page of section 3 that a generated header declares is generated as you look at it: it is the
page `atlas-cli manuals` would write from what goes to the header (names/) as it is now, your
unsaved edits included,
rendered by the pinned mandoc. Its head says so. When you name something, the page changes with
it. A function that no manual page is written for yet says so. Any other page is FreeBSD's.

- Links to other pages are followed inside the view, and **← back** returns.
- **Copy the page** copies its text. You can also select text across paragraphs and copy it as it
  is shown.

## FreeBSD's page

**View > FreeBSD's page** opens the FreeBSD page matched for the function in the evidence column's
place, from the pinned FreeBSD tree; **Back to the evidence** puts the evidence back. The page is a reference: nothing on it reaches a header unless you pull it
there, section by section, through a step's Fill in ([Steps](steps.md)).

![FreeBSD's page matched for sceTinyTakesPath](img/freebsd.png)

The head names where the page comes from: the tree, its commit and the file. A function with no
matched page says *no FreeBSD page is matched for this function*. The [evidence](evidence.md)
says whether the page agrees with the measurement.
