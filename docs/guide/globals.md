# Globals

A global in the C (`xRam…`, `iRam…`, or an object the image exports or imports by its NID) is
named with **Name it…** from its token menu, or with **Token > Name the global…**.

![Name it on sceTinyDeviceSize's global: device_size proposed, and what the datum is](img/name-it.png)

## Names proposed from the code

At the top of the dialog are the names proposed from what the code does with the global, each with
the fact it rests on and how it would be taken. For example, `sceTinyDeviceSize returns it: its read
at 0xcc7 reaches its return at 0xccf unchanged` proposes `device_size`. **Take device_size** names it
in one edit and closes the dialog. The token menu offers the same Take directly. A global whose
code proposes nothing gets no proposal and no Take.

## What is it?

The dialog first asks what the datum is:

- **a single variable**: a name and a type, at its own size;
- **a field of a structure**: a structure laid over the range around it. The range is inferred
  from the accesses around it (a proposal: change it as you read it), **range from** and
  **bytes**. Name the **structure**, and the field, given as its offset in the structure and its
  address.

The measured accesses are folded under their count. Click the count to list them.

Where the name goes depends on what the global is:

- an object the image **exports** (or imports from another library) is named in names/, by its
  NID, and the dialog says `names/, by its NID`;
- any other datum, an address of the image's own data, is named in annotations/, for this image
  only.

**source** is what the name rests on (by default, the code you read at the address), and **change**
picks another source. **Apply** is one edit. A name the measurement refuses is refused in the
dialog, and the dialog stays open.
