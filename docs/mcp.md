# Reading and describing a project with a model

`atlas-cli mcp --project /absolute/path/to/orbdata` serves a read-only MCP connection over stdio.
It opens the project's starting platform and firmware, with the same store, pinned tools and Atlas
queries as the desktop. Build it with `cargo build -p atlas-cli`; the executable is
`target/debug/atlas-cli`. Set `ORBATLAS_STORE` or configure the store as described in
[the project file guide](project-file.md). Missing project, store or pinned tools are reported on
stderr and exit with code 1; malformed CLI arguments exit with code 2.

Select a session explicitly with `--platform ps5 --firmware 13.60`. Both options are optional:
without a platform the usual starting platform applies; without a firmware the project's first
firmware need for that platform applies. An unknown platform or a firmware absent from that
platform's `store.needs` is refused, naming the selection. All tools read and submit on the
selected session; queue identities retain its platform and firmware. The desktop is unchanged.

**Hosted models are allowed (owner, 2026-12-02, atl-107),** superseding ATL-79's local-only
restriction. Results contain code from your firmware; the MCP client chooses the model that
receives them. Local models remain supported. The owner selected OpenRouter for hosted models
and `ureq` for the HTTP client on 2026-12-03; no benchmark is planned.

A model's interpretation is a choice, not a measurement. Each model choice carries
`Source::ModelReading { model, image, at, insn }`: the model's identifier, the image, its address,
and the instruction (mnemonic and operands) as the model read it. This provenance is written
in names/ and annotations/ so it survives a merge or squash and remains distinct from a person's
reading in evidence and review. Merging a model's batch is acceptance; a model never sets ready.
Names/ describes public API; annotations/ holds GUI-only locals, internal functions and globals.

Model identifiers follow one style: internal functions, locals and parameters use
`snake_case`; globals use `g_snake_case` (for example `g_ime_dialog_context`);
structures use `SceXxx` PascalCase (for example `SceImeDialogContext`). Public names
(functions and exported objects in `names/`) come from the platform and are outside
the rule; they stay untouched. A person's names and unchanged spellings kept from
a person's prior entry are never checked, even when the model changes a prototype
or type. Ordinary edit provenance is retained: `Label` can record `ModelReading`
for the kept name as well as the new prototype.
The sole model-facing rules text is [model-rules.txt](../crates/atlas-cli/src/model-rules.txt).
MCP serves that text in the server's `initialize.instructions`, so clients receive it
on connection. Describe uses the same text in its first-pass and escalation prefixes.
The submission gate refuses a nonconforming `Source::ModelReading` identifier with a
structured choice issue naming the item, its rule, the source and a conforming
suggestion where mechanical conversion is possible. A refusal applies no changes.

A text that no generated file may publish is refused at the edit that writes it, by a dry run too:
`not-publishable`, with the text, its words, the reason and what to write instead (the rules:
[names-schema.md](names-schema.md), "A text no generated file may publish"). Repair the text and send
the batch again. The gate holds a submission to the texts that it changes: a text of another function
that is in the names file already does not refuse it. `check` and the generator hold the whole file.

Read-only is the default: `submit_function` is listed for preview with `dry_run: true`.
An applying call requires `--rw`; add it to save accepted submissions to the project's current working tree. Both modes disable persistent
cross-reference and decompiled-C caches; C stays in memory for the session. The store is read only.

## Claude Code setup

Register a read-only stdio server with absolute paths:

```sh
claude mcp add --transport stdio orbatlas --env ORBATLAS_STORE=/absolute/path/to/store -- \
  /absolute/path/to/orbatlas/target/debug/atlas-cli mcp --project /absolute/path/to/orbdata
```

For an interactive session that can submit and save choices, register this server instead:

```sh
claude mcp add --transport stdio orbatlas-rw --env ORBATLAS_STORE=/absolute/path/to/store -- \
  /absolute/path/to/orbatlas/target/debug/atlas-cli mcp --project /absolute/path/to/orbdata --rw
```

To name PS5 13.60 in a project that also holds PS4, register a writing PS5 session:

```sh
claude mcp add --transport stdio orbatlas-ps5 --env ORBATLAS_STORE=/absolute/path/to/store -- \
  /absolute/path/to/orbatlas/target/debug/atlas-cli mcp --project /absolute/path/to/orbdata \
  --platform ps5 --firmware 13.60 --rw
```

Use the connection for the intended mode; `/mcp` shows its status. These commands follow
[Claude Code's stdio setup](https://code.claude.com/docs/en/mcp). The model must pass its own
model id to `submit_function`; MCP's `clientInfo` identifies Claude Code, not its model.
An accepted submission is saved without any git operation: no branch, staging, commit or pull
request. The owner reviews the files with `git diff` in orbdata. The describe script owns its
separate branch/commit/pull-request workflow.

## LM Studio

Load a local model with tool support, such as your Qwen model. In the chat's Program sidebar,
choose Install → Edit mcp.json, and merge this server into `mcpServers`:

```json
{
  "mcpServers": {
    "orbatlas": {
      "command": "/absolute/path/to/orbatlas/target/debug/atlas-cli",
      "args": ["mcp", "--project", "/absolute/path/to/orbdata"],
      "env": {"ORBATLAS_STORE": "/absolute/path/to/store"}
    }
  }
}
```

Save, enable the orbatlas tools for the chat, and ask for `list_functions` in a library first.
Use absolute paths: the client need not start the subprocess in the project directory.
See [LM Studio's MCP setup](https://lmstudio.ai/docs/app/mcp).

## Claude Code as a client for a local model

Save the same JSON as `/absolute/path/to/orbatlas-mcp.json`. First start LM Studio's local server
with a model that supports tools and its Anthropic-compatible endpoint. Then run:

```sh
ANTHROPIC_BASE_URL=http://127.0.0.1:1234 \
ANTHROPIC_AUTH_TOKEN=lmstudio \
claude --model '<your-local-model-id>' \
  --strict-mcp-config --mcp-config /absolute/path/to/orbatlas-mcp.json
```

Use the model ID loaded locally. If LM Studio requires authentication, use its local token.
This example uses the local endpoint; a hosted client is also allowed by the decision above. `/mcp` shows the server's connection status.
See [LM Studio's Anthropic compatibility](https://lmstudio.ai/docs/developer/anthropic-compat)
and [Claude Code's MCP configuration](https://code.claude.com/docs/en/mcp).

## Tools and ranges

| Tool | Arguments beyond `library` | Atlas query / result |
| --- | --- | --- |
| `next_function` | exactly one of `library`, `libraries`, `set`, or `functions` | `next_function`: returned function with PR/comment, or the next recursion group; `nothing left` on exhaustion |
| `list_functions` | optional `query` | `function_list`: grouped functions, names, NIDs, progress and evidence |
| `function_c` | `function` | `function_c`: C lines with Ghidra built-in integer types in accepted C spelling |
| `function_steps` | `function` | `steps` and `reading`: the GUI's names/ step rows and reading items, using its shared text functions |
| `function_asm` | `function` | `listing`: unchanged line tokens, including their instruction addresses; the cases of a jump table that is read are listed, a note at the jump says where one is not, and a table among the instructions is one line, no instructions. The code of a library that nothing measures begins with a `;` line that says so |
| `assembly_range` | `address`, optional `image`, `count` or `end` | `assembly_range`: bounded assembly, including shared code outside every measured function |
| `code_pairs` | `function`, `other` | `code_pairs`: an export's instructions here beside those on the project's other platform, and every reference that differs |
| `xrefs` | exactly one of `function` or `address`, optional `image`; data mode: `data: true`, `address`, `size`, optional `limit` | `call_sites` / `call_sites_at` for callers; `data_xrefs` for measured global accesses overlapping a data range |
| `types` | none | `layouts`: API structure layouts and evidence |
| `globals` | none | `module_state`: measured candidate ranges of global data |
| `sony_constants` | `words`, `value` or both | `sony_constants`: at most 20 integer constants of the system's own .NET files, each as the `name_source` of a value ([below](#names-of-constants)) |
| `submit_function` | `function`, `model`, `batch`, optional `image`, `dry_run` | Ordinary gate and Save; `dry_run: true` returns the gate result, pending C and reading without applying |

`function` is the identity returned by the API: an export's NID or `fn_<address>`, rather than its
display name. `address` is a string, either decimal or `0x` hexadecimal, preserving all 64 bits.
The non-code tools return pretty-printed API JSON, without inventing facts. The API's limits,
unknowns and refusals remain visible; `types` lists API layouts, and `globals` lists measured ranges,
rather than claiming a complete C type system or a complete inventory of variables.

`assembly_range` reads the session's platform and firmware and the library's base image,
or the optional measured `image`. `address` must be a decoded instruction start; an
instruction interior, non-executable data, unmapped address or unknown image refuses.
Alignment is established independently of the requested address using the ordinary listing
path, so bytes in the middle of an instruction cannot be reinterpreted as a new start.
`count` defaults to 64 instructions and is capped at 200. Alternatively, `end` is an
exclusive decimal or `0x` hexadecimal address string, with the same 200-instruction cap.
Supplying both refuses. The reply names its image, marks every instruction with its measured
function start or `outside any function`, and says when it is cut and where to continue.
It stops at the executable segment's end, before undecodable bytes, or before the next
measured function/export start, saying where that function begins. Read that start explicitly
to continue into the function. Normal line pagination also applies.

For example: `{"library":"libSceTiny","address":"0x123","count":16}`.
Model evidence must cite the described function or one of its direct callees, or a decoded
instruction start outside every measured function and export listing in its bound image
(such as a shared tail stub). Other functions refuse with `reading-outside-function`:
`<address> is outside function <own> and its direct callees`. Image ownership and exact
instruction quotations remain checked by the ordinary edit, submission, save and review gate.
A `global_instance`, the `image_structure` of the same batch it lays, and a field of a structure
that is laid may also cite an instruction of any function that accesses the global's bytes, itself
or through an element's address another function gives it; the refusal of another one names those
functions.
For `step:returns`, `step:arity` and `step:param:N` signature choices only, an export measured
as a whole function consisting of one indirect `jmp` may cite a caller in another measured
image of the same platform and firmware. Set the source's `image` to that caller image.
The cited instruction must belong to a function whose measured import binding calls this
export's NID. An image-wide import or a matching function name does not suffice. The gate
measures the thunk from its own binary; the submission cannot declare it.

A parameter that a function passes on unchanged to a system call has the same way out, for its name
and its type only (atl-107.92): the function's code shows nothing of it, so the source may cite a
call of the function in another image. Set `image` to the file name of a system library of the same
platform and firmware, measured or not, `at` to the call and `insn` to what the listing prints there:

```json
{"edit":"param","function":{"library":"libSceTiny","function":"<NID>"},"index":1,"part":"type",
 "text":"uint64_t","source":{"kind":"model-reading","model":"<model>",
 "image":"libSceTinyUser.sprx","at":"0x4a0","insn":"call sceTinyCreate"}}
```

The gate reads both sides in the images. In the function, the parameter's register must reach a
`syscall`, or a call of or a jump to a system call stub, on every way, before anything reads or
changes it. A move to another register reads it, but for `mov r10, rcx`, which a system call's fourth
argument needs; r10 then holds the parameter too. After the system call neither register may be read,
in the function, in the rest of a stub, or in a function that is called or jumped to while they still
hold the parameter. A jump through a register, as a stub's to what sets errno, is followed where the
code shows its address. Any other jump through a register or memory is refused while the parameter's own
register holds it, and wherever the jump may stay in its function, as one through a jump table: its
cases find the fourth parameter in r10. A jump leaves where it goes to an import by name, or where
three things together show it: the function closed a frame of its own before it, the target is a pointer
loaded whole and at no index, and the function has no instruction that no way is seen to lead to. Jump
tables are not read here. A place that a jump or a call goes to and that has no entry in the image's list
of functions, as assembly without unwind information, is read from its address on: by the same rules, to a `ret`, or into the next function of the list. One outside the code
of the image, one inside a listed function where none of its instructions begins, and a byte that does
not decode are refused. So is a `ret` or a jump out of a function that finds something else than the
return address on the stack while a register holds the parameter. In the caller, the instruction at `at` must be a call
of, or a jump to, this export by its NID and library: not the instruction that sets the argument, and
not a call of another function. A refusal says which of the two does not hold.
The function's own instructions remain the source of its other parameters, its arity, its return and
every text, that of the parameter's `doc` too.

Other steps and functions keep the ordinary image refusal. Saved and published sources retain the
caller image.
`arity` counts every integer argument, up to 22: the seventh and those after it are on the stack,
and `step:param:6` is the seventh. An arity the measured stack bounds contradict is refused, and
the arity's row in `function_steps` carries a `basis` for a count above six: how many are on the
stack, what was measured of them or that nothing was, and that the count rests on its source. A `float` or `double` parameter has its place in
the list (`index`) but does not count in the arity.
A `step:returns` type is held to the measured width, but `void` and a type wider than the code's last
write of rax are accepted with a reading as their source where no measured caller reads the result
and the function returns no converted errno. A `step:arity` count may go below a floor that only
FreeBSD's syscall table gives for the same number and nothing corroborates
([names-schema.md](names-schema.md)).
A listing is a pure read, not a per-session grant of evidence permission. `function_asm` still needs a function
identity; address-form `xrefs` still needs a containing function and refuses a shared stub.

Reading parameter names are settled by backed names/ choices, annotations/ prototypes, or the
checked libc declaration that supplied that export's C parameter names. The libc case states
the declaration, tree and page in its reading label; names/ choices take precedence. It does
not settle locals or internal functions. `function_steps` and describe use the same reading
as the desktop, without looking up another declaration.

`code_pairs` sets one exported function's code on the session's platform (`here`) beside its code
on the other platform the project holds (`there`), for a description of one side to be written for
the other. `other` names that platform, `ps4` or `ps5`; it works from either side. `here` is read
at the session's firmware; `there` at the first firmware the project needs of that platform, or its
newest measured one where that one is not measured. `there` is spelled with that platform's names
and annotations as their files are on disk at each call, never with this session's unsaved edits
of them. For example, in a PS5 session:

```json
{"library":"libSceTiny","function":"<NID>","other":"ps4"}
```

The answer is one JSON object a line, so a page of lines never splits one. The first line gives
the function, each side's `platform`, `firmware`, `image` and `start`, and how the code stands in
`code.is`:

- `paired`: the same instructions, by the comparison the take across platforms shows
  (decision-31 point 7), with its `level`. `identical`: every reference names the same thing.
  `same_references`: every import and export is the same one, and the rest is not shown the same.
  `same_instructions`: some import or export is another. `instructions`, `references_differ`,
  `same_texts` and `pairs` are counts. The level is of the function's own instructions and what
  they name: what a callee, an import or the kernel does on each platform is not compared, and may
  differ under an `identical` one.
- `different`: other instructions. Nothing is paired. An immediate or a field's offset that
  differs is another instruction, and so is the short form of a jump beside its long form.
- `not_exported`, `not_measured`: the library there does not export the function from its base
  image, or is not measured there; the latter says how to measure it.
- `not_read`: `platform`'s image is not in the store, or it has no unwind entry for the function,
  as assembly may not. Nothing is known of whether the code is the same.

Then a line `{"reference":{"here":...,"there":...}}` for each reference not shown to be the same,
each side with its instruction's address, its `target` (an import, an export, an internal function,
a string or data) and the `text` its bytes read as, where it only takes their address. A global, a constant in read-only data and an internal
function are always listed: the comparison cannot show that two of them are the same one. Read what
they hold before a claim is carried over. A string counts as the same one only where the instruction
takes its address, it has at least 4 characters and the two texts are equal up to the first NUL;
any other is listed as data. Each text taken so has a line `{"same_text":{"here":...,"there":...}}`:
read it, since a table can begin with bytes that look like a text, and its rest is not compared.
Then a line
`{"pair":{"here":{"at","insn"},"there":{"at","insn"}}}` for each instruction, in order, with
`"differs":true` where a reference line is about it. A side's `at` and `insn`, with that side's
`image`, are what a `model-reading` source on that platform cites. Never cite the other side's:
that address is another place there, and the gate takes it where the same instruction happens to
stand at it. A pair is a place to read, not a source for the claim: a batch for the other platform is
built, submitted in a session on it and reviewed as any other. Internal functions and alternate
images are refused. The listing ends at 4000 instructions, so a longer function has fewer `pairs`
than `instructions`. The tool writes nothing. Both images' code, and of the other
platform's measurement which image it is of and where its functions start, stay in memory until
another library is asked about. An image that could not be read is tried again once its file
changes.

`next_function` takes either `{"library":"libSceTiny"}` or
`{"libraries":["libSceTiny","libSceTinyCaller"]}`. It first answers a function returned by the
owner, with its unchanged comment and pull request. Then it answers pending functions bottom-up:
internal leaves before callers, recursive components together, exports last. Ties use addresses;
identities carry platform and firmware. Readings that satisfy `Reading::may_submit` are skipped:
every open item has a nonblank reason, or all items are settled. They come back only when the
owner returns them in review with a comment, keeping returned work first. Their callers can
then advance. Unknown libraries refuse. The describe harness calls this query between conversations;
asking it repeatedly
without settling or justifying the current function's open items returns the same work.

API answers and nonempty MCP answers include `counts` for the whole selection, including the group being answered:
`pending_candidates` counts unreturned functions not yet proved eligible for submission by
this query; `returned` counts functions with owner returns, once per identity even across
multiple PRs, including unavailable returns. Their sum bounds the remaining work from above.
`pending` is the exact unreturned, answerable count when known, otherwise `null`: the queue
does not read every later function's C just to count it. Thus `pending_candidates` can include
already settled or unavailable functions beyond the next group. `total` counts enumerated
identities, including settled and unavailable items; unenumerable images contribute no guess.
Counts cover the selected closure for sets/functions and the whole requested libraries for
library selectors. An exhausted queue has zero pending candidates (diagnostic returns may
remain). The describe run cursor excludes attempted graph identities from counts; unavailable
diagnostics stay included. MCP retains its `nothing left` text on ordinary exhaustion;
the corresponding API answer has zero pending counts. Counts change no scheduling or recursion-group rules.

For consumer work, pass `{"set":"mesa"}` (also `{"set":"sets/mesa.list"}`), or an ordered
explicit list: `{"functions":[{"library":"libSceTiny","function":"<NID>"}]}`. Each identity
may include `image`, resolved exactly as for `function_c`: an explicit base-image name selects
its base graph vertex too. Target spellings are resolved in returned firmware contexts
as well, so an explicit base-image target keeps the same returns, exact identities,
comments and priority as its implicit spelling. Every explicit identity is validated before
traversal; unknown libraries, exports, internal starts and images refuse with `isError: true`, naming the list
entry and the resolver's reason. Sets use the existing `sets/<name>.list` reader, preserving entry order.
These selectors first answer returned work in the selected closure, then pending transitive
callees within the project's libraries, then the targets. Callees precede callers; recursive
components stay together, and shared callees appear once. Internal work precedes targets where
edges allow; otherwise ties follow target order, then address. Target-to-target dependencies
can override set order. The same `Reading::may_submit` skip and review return rule applies as in
the library queue. A set export absent from the selected platform or firmware is reported in
`not_answerable`, while available
members continue. Only libraries reached from the targets are loaded at the selected session's
platform and firmware. A reached library unavailable there is reported in `not_answerable`
with its reason; an unrelated library measured only at another firmware is never opened.
A pull request with returned functions that cannot be read now is told in `unread_pull_requests`
with its reason; its returns stay in the queue as last known.
Unknown or malformed sets refuse. Library selectors retain the whole-library
queue, including unrelated internals. Describe's first pass uses this same target selection.
Ordinary work comes only from the selected session's targets and transitive callees.
Another platform or firmware contributes only its own in-scope returns and their dependency
closures, including recursion groups; an unrelated return cannot introduce target copies there.

Each `next_function.functions[]` item includes `callers`, a compact projection of the GUI's
call-site query. It keeps the **first 3 sites per source**, in index order (image, then call
address): the own image, other libraries, and each corpus separately. Every group retains
`total`, including omitted sites, and `not_run`, the count of images not run. Each site keeps
`caller` (display name and function start), the export's `nid` where known, `image`, `at` (the
call address), the caller's `function` identity where navigation is available, and `record`.
A reached record carries measured argument writers, widths, address/zero observations and
result use; an unreached record keeps its reason. These measurements do not supply arbitrary
numeric argument values. `problems` reports unavailable caller evidence without blocking the
queue. Use `xrefs` to read the full list and image diagnostics.

For project-library callers, exports keep the GUI's names/ or existing known name, else their
NID. Internal functions use annotations/ labels, else `fn_<start>`. Export identity remains in `nid`
even without a name. The GUI, MCP and describe use the same naming and summary projection.
For example, `xrefs` accepts `{"library":"libSceTiny","function":"fn_550"}`;
`{"library":"libSceTiny","address":"0x551"}` asks for the containing function's same
sites. Both forms retain optional `image`; supplying both selectors or neither refuses.

To find readers, writers and address-takes of global data, use:

```json
{"library":"libSceTiny","data":true,"address":"0x8000","size":"0x10","limit":100}
```

This asks the shared `Atlas::data_xrefs` API for measured accesses overlapping
`[address, address + size)` in the session's platform and firmware. Optional `image` selects
that exact measured image; omitted means the base. No measurement is borrowed from another
image, and the query does not decode or decompile the binary. `address` and positive `size`
are decimal or `0x` hexadecimal strings, preserving all 64 bits. Overflowing ranges refuse.
`function` cannot be combined with data mode; `size` and `limit` require `data: true`.

The answer carries `platform`, `firmware`, `image`, `start`, `end`, `total`, `accesses` and
`notes`. Accesses are ordered by instruction address, then data address. `limit` defaults to
100 and accepts 1–1000; `total` counts all matches before the bound, and a note says when cut.
The ordinary line pagination below still applies to this bounded JSON answer.
Each access carries `at` (instruction address), `address` (data address), `width` (bytes),
`kind`, and its recorded function's identity, start and Module state display name.
Names use names/ or an existing known export name, then an internal annotation label or
`fn_<address>` as appropriate. `function: null` explicitly means no containing function
was recorded; the notes say so.

The answer uses `read`, `write`, `read_write`, and `address` (address-take);
an address-take has `width: null`. Unrecognized measured kinds stay `unclassified` with their
original spelling. A missing width stays null and is reported: only the recorded data address
can then be matched, without assuming an access span. An image whose globals scan did not
run refuses, naming the image; a scan that found nothing is a scan, so its image, like a measured
range with no matching access, returns `total: 0` ([measure.md](measure.md)). Notes retain the scan's
method, assumptions and undecoded functions. The scan covers known writable-data addresses
found through RIP-relative operands, relocated slots and tracked `lea` values; computed
addresses it cannot follow may still be accessed. These are static measured accesses, not a
complete inventory of runtime readers and writers.

`function_steps` reads both answers at the same revision and returns pretty-printed JSON:
`function`, `names` (name, progress group, counts, percent, default current row and `steps`),
and `reading` (image, address, title, completeness, submission eligibility and `items`).
Each step retains its kind, argument position and API state, with the label and value the GUI's
step list shows. Each reading item retains its stable key, with the GUI's label, needs and
left-open reason (null where absent). These strings come from `atlas_api::words`, which the GUI
also calls; no second progress or reading computation runs in MCP. The default current row
matches a GUI with no viewer-specific jump or skipped steps. Internal `fn_<address>` functions
have `names: null`, since the GUI shows their reading items without public names/ steps.
Unknown functions and unavailable readings refuse rather than appearing complete.

Where Sony's table in the store names an error code of the function, the answer also has
`error_names`: for each code that the measurement shows the function returning or that its `errors`
list holds, the `code`, its one `name`, the `source` an `error_name` edit cites, `in_errors`
(whether the list holds the code), `named_now` (the name the entry has, or null) and `returned_at`
(the instructions that set it). It is never a listing of the table. A dry run's `function_steps`
does not repeat it.

Every reading tool accepts `start_line` and `end_line`: 1-based, inclusive, at most 200 lines. Defaults are
1 and `start_line + 199`. The text begins `Lines <start>-<end> of <total>`. MCP `_meta` also carries
`total_lines`, `start_line`, `end_line` and `next_line` (null at the end). Request the next range to
continue. A range beyond the end is empty; reversed, zero and oversized ranges are refused.
JSON pages may split an object: concatenate their bodies before parsing JSON.

For example, `function_c` arguments:

```json
{"library":"libSceTiny","function":"fn_550","start_line":1,"end_line":80}
```

## Submitting or previewing a function

`submit_function` takes four required arguments:

- `library` and `function`: the same identity as `next_function` and `function_steps`, an export's
  NID or an internal `fn_<address>`. The optional `image` selects a measured binary; omitting it
  selects the base image. Each nested edit must retain that same full function identity.
- `model`: the model's nonempty id. Every `Source::ModelReading` in the batch must name this id;
  a different model is refused with the offending source intact.
- `batch`: the whole submission as Atlas `Edit::Batch` JSON, `{"edit":"batch","edits":[...]}`.
  Include every names/ and annotations/ choice and its source, plus `reading_open` edits for
  anything left open. It uses the same API edits and gate as the GUI and describe script.

The optional boolean `dry_run` defaults to `false`. With `dry_run: true`, the tool is
available without `--rw`. It applies the batch only inside the GUI's pending-edit
transaction and runs the ordinary submission gate. No files, project revision, Undo
history or pending choices change, including on refusal or error.

A dry-run result has `dry_run: true`, `c` (the same rendered text as `function_c`) and
`function_steps` (the same names/reading projection as the tool of that name, for the
pending C). Passing the gate returns `accepted: true`; item refusals retain the exact
ordinary gate fields (`refusal`, `items`) alongside these preview fields and set
`isError: true`. A request failure that prevents a preview returns the ordinary
structured request refusal. A dry run never has `applied` or a save report.

Preview a prototype change first, read the resulting locals and reading keys, then
send the corrected whole batch with `dry_run: false` (or omit the field). This lets
you name locals generated by the new prototype before the one applying submission.
The preview renders the gate's existing decompilation; there is no second decompile.

Prototype types must reach the function's declaration in the final C. The decompiler
keeps fixed-width, size and common POSIX typedefs, including `pid_t`, `off_t`, `ssize_t` and
`mode_t`, and recognizes structures from the image's annotations. A structure added
in the same batch is available to prototypes regardless of edit order; an earlier
structure is available too. Both `Type *` and `struct Type *` name a structure pointer.
Names and annotation prototypes also resolve types through the generator's pinned
FreeBSD header catalog. A resolved header alias handles a function/type name collision
in decompilation. The gate uses that image's exact alias and constant-set enum bindings,
retaining the stored spelling. Arrays decay only in parameters;
an array return is refused. A new or changed unusable type is refused with its choice
key, source and type name. A parameter name or source edit does not recheck unchanged
types. An open-reading reason cannot excuse a changed prototype type that does not reach C.

A parameter or a return may be a function pointer with its signature, `void *(*)(void *)`, spelled
without a name. The C shows it as `code *`, which the gate accepts as that type; the
signature stays in names/ or annotations/ and in the header. A malformed signature is refused, and so is
one that names a type nothing declares ([names-schema.md](names-schema.md) has the rules).

Local names are checked against uses in the final C. Naming one merged value can
expose another local; pending names are retried against the resulting storage map.
A local choice that still names no use is refused with its choice key, source and
reason, even when that reading item has an explicit open reason. A declaration
alone does not count as an applied name. Reading keys describe the locals shown in
that same pending C.

A key may exist only after another edit of the batch: a prototype, a type or another local's
name can give the C a new local. The batch may hold the two in any order: an edit refused on the
C so far is tried again after the others, until a pass over the batch applies none. A key that no
resulting C has is refused at its own path, and the whole batch with it. Edits that need each
other can never apply, so each is refused so.

The order still decides three things. Of two edits of one choice the last one listed holds,
whatever their kinds: a local's storage, a global's bytes, a structure of the image, a measured
layout, a part of the function's names/ entry. While the first waits for another edit, the later
one waits with it. A rename of a structure respells the types that edits listed before it give, and
a delete is refused for one that names the structure; an edit listed after a rename gives the new
name. And a reason for an open step is taken only if no edit listed before it does that step.

Whatever the order, a batch is refused if a type it gives names an `SceXxx` that this library's
files do not declare when the batch is done, or if any type names a structure the batch took away.
Another library's structure does not count. Make the structure in the same submission
(`image_structure`), or give `void *` or an integer type: a handle, an enum or a typedef such as
`SceKernelEqueue` has no structure to declare. A type that was already undeclared before the batch
does not hold back other edits.

For example, this synthetic batch leaves an internal function's name open. Replace the identity,
image, address and exact quoted instruction with the reading tools' answers, and include choices
or explicit reasons for **all** other open items before submitting:

```json
{
  "library": "libSceTiny",
  "function": "fn_600",
  "model": "synthetic/model",
  "batch": {
    "edit": "batch",
    "edits": [{
      "edit": "reading_open",
      "function": {"library": "libSceTiny", "function": "fn_600"},
      "item": "function:0x600",
      "reason": "Needs a caller that shows the meaning",
      "source": {
        "kind": "model-reading", "model": "synthetic/model",
        "image": "libSceTiny.sprx", "at": "0x600", "insn": "push rbp"
      }
    }]
  }
}
```

Use the exact reading `key` returned by `function_steps` for `item`; names/ form steps use
`step:<kind>` or `step:<kind>:<position>` (argument positions start at zero). A reason permits an
item to remain open; it never supplies a choice or excuses an unsourced choice. A read-only global
constant with no measured access and no annotation stays in the reading and may be left open
with a reason. It does not block unrelated function edits; editing that global still refuses
with its own layout-evidence check. A globals scan that did not run, unreadable data and broken
annotations still refuse the submission; a scan that ran and found nothing does not. A public
description uses `{"edit":"doc","function":{"library":"...","function":"..."},
"param":null,"text":"...","source":{...}}`; a local uses `Edit::Local`, and an internal
function's name/prototype/description uses `Edit::Label`, with the same sourced API fields as
the desktop. A public function measured variadic takes
`{"edit":"variadic","function":{...},"source":{...}}` in place of `arity`, with only the parameters
before the variable list, at least one. How many there are is a reading, each parameter with its
source, and not measured: a function measured variadic takes them whether or not it has a floor or a
ceiling. A function measured fixed, or with no verdict, refuses it
([names-schema.md](names-schema.md)). The edit variants and their wire fields are defined by
[`atlas_api::Edit`](../crates/atlas-api/src/lib.rs) (the serialized tag is `edit`, in snake_case).
Model sources carry `kind: "model-reading"`, `model`, `image`, `at` and `insn`. Evidence must
pass the ordinary instruction, image, function scope and quotation checks described above.
The type of a structure's field may cite a console's run instead: `kind: "model-run"`, `model`,
`run` and `tag`. It is refused, with the reason, where the values known of that observation do not
show a field of that width at the field's offset
([names-schema.md](names-schema.md#a-models-choice-by-a-consoles-run-atl-10794)). The field's name
keeps a `model-reading` source.
The number of a constant may cite a run too, in `constant_value` and in a row of `constant_own`: `tag`
is then an observation that holds the number beside what a person at the console did or saw. It is
refused where the observation does not show that number alone, does not fit the field's width, or is
not of a field that has the set as its type. What the run's record leaves out or does not read of that field is in `notes` of the
dry run and in the `message` of the answer ([names-schema.md](names-schema.md#the-number-of-a-constant-by-a-run-atl-107119)).
The size of a structure that no measurement gives may be the length the library hands on with its
pointer: `{"edit": "structure_size", "layout", "size", "source"}`, after the `structure` edit that
names it and before the edits that divide it. `types` lists the constant numbers handed on. The source
is a reading of the instruction that sets the number, in whichever function that is, and says that the
model reads the number as the length. It is refused at `source` where that instruction sets no number
that goes with the pointer or something known of the structure says another size, and at `size` where
the number is another
([names-schema.md](names-schema.md#where-a-field-begins-and-what-the-code-was-read-doing-atl-10787)).

The name of an error code is Sony's own, so its source is not a reading: take `name` and `source` from
`error_names` of `function_steps`, and add your id to the source as `model`:

```json
{"edit":"error_name","function":{"library":"libSceTiny","function":"AAAAAAAAAAA"},"code":"0x80FF0001",
 "name":"SCE_TINY_ERROR_ONE","source":{"kind":"sony-name","image":"system/common/lib/Sce.Tiny.dll.sprx",
 "platform":"ps4","firmware":"11.00","value":"0x80FF0001","enum":"Sce.Tiny.Common.ErrorCode",
 "model":"synthetic/model"}}
```

The name, enum, assembly and platform are held to the store's table at once, and the edit is refused
where no store or no table is read. The function's `errors` must hold the code; for a code they do not
hold, give `returned` too, a `model-reading` of where the function returns it. A name that a person
gave is neither replaced nor removed ([names-schema.md](names-schema.md)).

Quoted and listed instructions share one renderer that collapses whitespace runs and trims
the ends; operand spelling and instruction-start addresses must still match. A model cannot set or change ready,
including through nested or copied entries.

### Constants of a function

A set of constants is recorded with the function that takes or returns it. `constant_own` makes a
new set. Its `of` names the return or a parameter of the submitted function, which gets the set as
its type. A `bind` in place of `of` binds the set and keeps the recorded type, so the header still
declares `int32_t`: prefer `of`. Each row has its own source, and `source` is that of the type or of
the binding:

```json
{"edit": "constant_own", "library": "libSceTiny", "set": "SceTinyMode", "kind": "enum",
 "base": "int32_t",
 "of": {"of": "returns", "function": {"library": "libSceTiny", "function": "..."}},
 "rows": [
   {"value": "0", "name": "SCE_TINY_MODE_NONE", "source": {"kind": "model-reading", "...": "..."}},
   {"value": "1", "name": "SCE_TINY_MODE_ONE", "source": {"kind": "model-reading", "...": "..."}}],
 "source": {"kind": "model-reading", "...": "..."}}
```

`of` for a parameter is `{"of": "param", "function": {...}, "index": 0}`, and for a field of a
structure of the function `{"of": "field", "function": {...}, "layout": "libSceTiny:<NID>:arg0",
"index": 1}` ([below](#constants-of-a-field)); `bind` is
`{"target": "returns", "function": {...}}` or `{"target": "param", "function": {...}, "param": 0}`.
The set, its type and the function's other choices go in one batch.

- The source of a value is an instruction of the submitted function or of a function that it calls
  directly. It can also be data, outside the executable segments, that one of them refers to with a
  rip-relative operand: `at` is the address in that operand, so a table is cited at its start, and
  `insn` is the bytes from that address on (`"01 00 00 00"`). Data that no such instruction refers
  to is refused.
- The instruction names the number of the row: a compare that asks for equal, a test of its
  one bit, a `bt` of a constant mask by the value, the jump of a switch or the load from a table that
  the value is the index of, the `lea` of a table that is searched for it, or the instruction that
  makes the number where it is returned (`mov ebx, 1`, not the `mov eax, ebx` behind it). A range
  (`cmp x, 2` and a jump above), the copy of a parameter and a call name none, and the row is
  refused. So is a number that the instruction asks of something that is not followed to the
  parameter, a flag of the library's own for one. Bytes of a table count where the code compares the
  value with that row or returns it. Where the function only hands the value on, cite the compare in
  the function that it calls directly. A number that no instruction shows may cite a run on a console
  that shows it (`model-run`). Leave out one that neither shows: a person may record it
  ([names-schema.md](names-schema.md)).
- The set is a type of its name, so a new one needs a name that nothing uses. A name is refused that
  another function, structure, local or global has as a type already, in any image of the library
  and on either platform. The refusal names them. A type of FreeBSD's headers (`mode_t`), a word of
  C or C++ and a name that the library's header has are refused too.
- A value has to fit the base of its set. Take the base with the sign of the parameter's type: what
  callers pass is asked for as that base reads it, `0x80002200` (2147492352) for `uint32_t` and
  -0x7fffde00 (-2147474944) for `int32_t`. A `uint64_t` parameter that is passed more than 0x7fffffffffffffff gets no set: its row
  is refused as too large, so leave the parameter its plain type, and never make an `int64_t` set
  with the negative number. Its name is not a word of C or C++, a type, a function, an
  object, a structure or a set of the library, nor the name of another number there: the header
  defines each name once.
- Another function uses the set by its name: a `param`, `returns` or `field` edit with `SceTinyMode`
  as the type. The set is not made again.
- `constant_value` (`library`, `set`, `value`, `name`, `source`) adds a value to a set that the
  submitted function uses. It changes a value, and `constant_remove_value` removes one, only where no
  other function, structure or global uses the set. The refusal names the others. A value that the
  set does not have is not removed.
- The source of a value may be replaced also where others use the set: `constant_value` with the
  `value` and the `name` that are there and another `source`, which is held to the rules of a new
  value's. The `name_source` and the `note` that the value has stay where the edit leaves them out;
  `"note": ""` removes the note, where no other function uses the set. A source that a person gave, of
  the number or of the name, is never replaced, whoever uses the set, and a value that has one is
  neither removed nor moved to another number. An edit that leaves the value
  as it is changes nothing and is refused.
- `constant_make` with `from` takes the names of a FreeBSD header, for example
  `{"tree": "11", "header": "sys/sys/mman.h", "prefix": "MS_"}` with `kind` `flags` for the flags of
  `sceKernelMsync`, and binds them with `bind`. It takes `values` too, all of them under its one
  `source`. A `param` edit with the set as the type, in the same batch, makes the header declare it.
  The save then writes the header's values to a file of `external/freebsd-man/constants/` too, which
  goes in the same commit.

#### Names of constants

Where the name of a value is that of a constant in one of the system's own files, the row (or
`constant_value`) says so in `name_source`, beside the `source` that shows its number:

```json
{"value": "255", "name": "SCE_TINY_USER_ID_SYSTEM",
 "source": {"kind": "model-reading", "model": "synthetic/model", "image": "libSceTiny.sprx",
  "at": "0x640", "insn": "cmp edi, 0xff"},
 "name_source": {"kind": "sony-constant", "model": "synthetic/model",
  "image": "system/common/lib/Sce.Tiny.dll.sprx", "platform": "ps4", "firmware": "11.00",
  "type": "Sce.Tiny.Users", "field": "UserIdSystem", "value": "0xFF", "integer": "int32_t"}}
```

`sony_constants` finds the constant and answers with the `name_source`, without `model`, which you
add. `words` are parts of the type's or the field's name, in any case and order, or a whole name
(`SCE_TINY_KEY_CROSS`, `Sce.Tiny.Keys Cross`), which then comes first. `sce`, which every name has,
and a word of less than 3 letters or digits find too much: the search leaves them out, says which in
its first line, and only orders the answers by them. A search of such words alone is refused, also
beside a number. `value` is the number, decimal or `0x`
hexadecimal. It answers with 20 constants at most, says how many there are and has no next page: give
more words. It looks in the platform and firmware of the session. An error code is not among them,
whatever type it stands in ([names-schema.md](names-schema.md#the-name-of-a-constant-in-the-systems-own-files-decision-25)
says what makes one). Their names come from `function_steps`.

The limit is for one answer and is no wall: many questions can gather many names. A list gathered so
is against decision-25, which lets a model take one name for one constant.

- It backs the name alone. Without a `source` of its own, native code or a run on a console
  (`model-run`), the value is refused, whatever the number there is.
- The file, the type, the field, the number and the type of the integer are held to the store at
  once, and the edit is refused where they differ or no store is read. The platform and the firmware
  are the session's: another firmware may have another number there.
- Where the number there is another than the value, the value needs a `note` that says why it is the
  same constant. The header has the value that native code shows. `integer` says how the number there
  is read: `0xFF` is 255 in an `uint8_t` and -1 in an `int8_t`.
- A field whose name begins with `SCE_` gives its name letter for letter. Any other field
  (`UserIdSystem`) is no name for C: the spelling is yours, and the header says so.
- A value that is there already gets one by `constant_value` with the value, the name and the
  `source` that it has, also where other functions use the set.

A submission takes no other edit of a set: its kind, its base, its name, a binding on its own and
its removal are the owner's.

A global's type (`global_variable`, `global_scalar`, `global_instance`, `global`, `object`) whose
size is known to differ from its global's is refused in the dry run and the submission with both
sizes and where the global's is from: the image's export table, or a loop that goes over it to a
constant end. An array of a structure is a `global_instance` with its `count`
([annotations-schema.md](annotations-schema.md)).

A `global_instance` may be submitted from any function's batch in the same image, with the
structures it needs, whether or not that function refers to the global. What supports it is the
accesses of every function of the image to its bytes, writers and readers, and one that no measured
access supports is refused. This is for a new instance on data that no global names yet. A change to
a global that is there already (one value or an instance: its name, its count, its removal), a new
`global_variable` and a change to a structure that is there already are still submitted from a
function that refers to them. Where the code reaches an array only at `base + index * step`, give
the structure the step as its size: an access of that step is held to the fields as one at a known
address is, and `step-not-the-element-size` says the step where the size is another. A step can also
be several elements, where the compiler unrolled the loop: then the size is the bytes after which
the loop's accesses repeat, and an array of it is supported where those of every function that goes
by the step do. A loop of only two elements a turn must also reach each in more than one place, as
two equal fields half a structure apart look the same. The message says what the `count` rests on:
the loop's end or the guard that bounds the index, or that it is unknown, as it is where a part of
the index is not bounded. The count is a choice, never a measurement.

`global_variable` uses the desktop editor's annotations check, also used by check and Save.
A scalar refuses an access beginning inside it. An array instead accepts measured accesses
aligned to and as wide as one element: byte reads anywhere in `uint8_t [152]`, or four-byte
accesses at multiples of four in `uint32_t [38]`. A mismatching access is refused with its
offset, width and element type, recommending a structure for such a buffer. Element sizes
must be known. An unknown-width access (taking an address) is accepted only at an
element's start, for scalar and structure elements alike. Multidimensional arrays are
checked at their innermost elements; known-width accesses to structure elements need
a known layout and must fit wholly inside one element and one field. Unknown layouts,
padding accesses of known width and accesses crossing fields or elements refuse.

The result has the same JSON in `structuredContent` and in a text content block, without
pagination. On acceptance, `isError` is false and the object contains:

- `applied`: the gate's `Applied` (revision and message); the whole batch was one session edit.
- `batch`: the accepted input batch; `changes`: the API's unsaved file/part list before Save.
- `open.names`: the keys of the steps a person can still close, those a reason is taken for, with
  shared GUI labels/values and notes (including left-open reasons); `open.reading`: open reading
  keys, shared labels/needs and their raw `reason`.
- `save`: the ordinary `SaveReport`, including `edits` and `refused`. Files are written through
  the app's normal Save path, and nothing is committed.

On a gate refusal, `isError` is true and `structuredContent` is the gate's `SubmitRefusal`
**unchanged**, for example:

```json
{
  "refusal": "items",
  "items": [{
    "item": {"item": "reading", "key": "<key from function_steps>"},
    "label": "<shared GUI label>",
    "why": "<what is missing or why the source was refused>",
    "source": null
  }]
}
```

Every missing item and refused source is retained, with its identity and GUI wording. An item
identity can be `step` (kind/position), `reading` (key), `choice` (key), or `edit` (nested index
path/field); a refused source is included in `source`. Request refusals retain
`{"refusal":"request","why":<API Refusal>}`. These are tool results the model can correct,
not JSON-RPC protocol errors. A gate refusal applies and writes nothing.

Dry runs and the applying gate use Save's complete file preflight, including its proposed
on-disk dependency checks. A file fault is a `choice` issue whose key retains the file and
entry path, and whose reason retains the check's code (for example `missing-returns`). An
open-step reason never excuses a file that Save cannot persist.

Save first runs all file checks, including changed-on-disk, before writing any submission
file. If a check refuses, it writes nothing, undoes the entire submitted batch once and drops
its redo entry. `isError` and `rolled_back` are true. Earlier pending edits and their history
are preserved; the session keeps its original disk baseline, so a later Save still detects
an owner's concurrent change. Files are never restored or reloaded by submission rollback.

If checks pass and a write fails, `isError` is true and `rolled_back` is false. The session
retains the submitted choices. `written` and `not_written` list the file paths, `save.refused`
keeps each ordinary `FileRefused` (path, why, `changed_on_disk`, faults and edit), and
`surviving_changes` lists pending session edits. Written files remain visible in git diff;
MCP makes no attempt to restore them. `applied`, `changes` and `open` describe the accepted
trial; `revision` names the session after Save or rollback. Ordinary GUI Save retains its
partial-write behavior. A failed Save request reports `rolled_back: false` and keeps its API
refusal under `save_refusal`; a failed detail query is retained under `details_refusal`.
MCP never confirms an overwrite. Inspect the structured report and `git diff` before continuing.
Missing/malformed tool arguments remain JSON-RPC errors; an applying call without `--rw` explicitly names
that required switch. `dry_run` must be a JSON boolean.

The protocol supports `initialize`, `notifications/initialized`, `ping`, `tools/list` and
`tools/call`, with MCP version negotiation (2024-11-05, 2025-03-26, 2025-06-18, 2025-11-25).
Unknown versions negotiate 2025-11-25; the client decides whether it can proceed.
Frames are newline-delimited JSON-RPC 2.0, capped at 1 MiB per input message. Replies are flushed
immediately. Notifications have no reply, EOF ends the session, protocol errors are JSON-RPC
errors, and API refusals are tool results with `isError: true`. Calls run sequentially; cancellation
notifications do not interrupt an in-flight decompilation.

### Constants of a field

The values of a field are often tested by another library than the one that fills the structure. A
value of a set that is the type of a field may cite that library: `image` is its file name, and `at`
and `insn` are the instruction there that tests or compares the field with the value:

```json
{"edit": "constant_own", "library": "libSceTiny", "set": "SceTinyButtons", "kind": "flags",
 "base": "uint32_t",
 "of": {"of": "field", "function": {"library": "libSceTiny", "function": "..."},
        "layout": "libSceTiny:<NID>:arg0", "index": 0},
 "rows": [
   {"value": "8", "name": "SCE_TINY_BUTTON_OPTIONS",
    "source": {"kind": "model-reading", "model": "...", "image": "libSceTinyUser.sprx",
               "at": "0x4f19", "insn": "test cl, 8"}}],
 "source": {"kind": "model-reading", "...": "the type of the field, read in the function itself"}}
```

- The image is one of the same platform and firmware, and it imports a function of the library that
  takes a pointer to the structure: one that the structure is laid over an argument of, or that has
  the pointer as the type of a parameter. The image does not have to be measured.
- The tool follows the structure in that image from the call of the import, through registers, the
  frame and direct calls, to the instruction. It takes `test` and `bt` with an immediate, `and` with
  one where only the zero of the result is asked for, the sign tests, and `cmp` with an immediate
  where `e` or `ne` decides, of the field's own bytes. The
  number is counted in the field: `test byte ptr [r14+6], 0x40` of a 32-bit field at +4 is 0x400000.
- Refused are a number that is not the one there, a test of another field, and an instruction that
  compares nothing with a number, as an `and` that only masks.
- What is not followed is refused for a model: a buffer that is not known to be the structure; a value
  that is shifted first or kept in memory; a field that the code may have written since the call. It
  may have where the structure, or anything below it in the same frame, is given to another import or
  to an indirect call; where its address was stored and a call follows; and where the code writes
  through what such a call handed back, or gives that on. In a function that is given the structure a
  write counts on whichever way it is. In the function that has the structure in its frame it counts
  too, but for a store of zero over the whole field. A function that has the structure of its argument
  filled is read as a caller in the image calls it that has the structure in its frame. Without one the
  structure may be the image's own data, what another argument points to, or at any address out of
  memory. An import with no measured ceiling of its arguments may take every register. A function with
  a jump through a register or memory shows nothing, as one with a jump table for a switch, unless the
  code shows that the jump leaves: the function closed a frame of its own before it, the target is a
  pointer loaded whole and at no index, and the function has no instruction that no way is seen to lead
  to. Cite another test of the same value where there is one.
- A person's reading of it is taken, and the save, the review and check say that the tool did not
  verify it.
- Everything else of the submission stays with the function's own code: the name and the type of the
  field, and each value of a set that a parameter or a return has.
- The structure's functions use the set. Its values are changed or removed only where no other
  function is given the structure and nothing else uses the set. A source alone may be replaced.
- The instruction proves the number and not the name. The name is a reading of its own.

### Variable reasons and changed C

A `reading_open` edit for `variable:<name>` records a `fingerprint` in the existing
annotations entry. The server computes it from the current C; clients do not supply it:

```json
{"type": "uint32_t *", "first_use": "0x120"}
```

`type` is the C declaration's type spelling, including pointer and array declarators,
with whitespace normalized. `first_use` is the lowest instruction address attached to
a token using that variable; declarations do not count. A part the C does not give is
left out: an undeclared `&stack0x...` has no `type`, a declaration no instruction uses has
no `first_use`, and a variable with neither records `{}`. An absent part is compared like
any other, so such a variable can be left open and is not returned again until the C says
something else of it. Nothing is invented from the function start or a neighbouring token,
and a change of a variable recorded as `{}` that leaves it without both parts is not seen. A `local:` key is
the local's storage, which is its identity, so its reason needs no fingerprint. The schema addition is optional and keeps existing files readable.

Where C is read, the ordinary `Atlas::reading` path compares saved variable reasons
with the current items. `function_steps`, the GUI reading and review, submission and
`next_function` all use that result.

The decompiler numbers its variables again when the C changes, so a reason follows its variable by
the fingerprint, not by the name it was saved under. For one function:

1. the saved reasons are grouped by fingerprint;
2. the open variables of the current C are grouped the same way;
3. a group of the same size on both sides is paired in the order of the numbers (`uVar9` before
   `uVar10`), and each reason applies at once to the variable it is paired with;
4. a group whose sizes differ is stale, all of it: which of its variables came or went is not known.

A reading shows a followed reason under its variable's key of now, and no edit is needed for it. A
reason without a fingerprint, or with an empty one, is never followed. In a stale group a reason is
**moved** where the C still has a variable of its name and **orphan** where it has none; an entry
without a fingerprint is **unverified**, or an orphan likewise. The reading retains the old reason
in `stale` (`status`, `reason`), displays it as a stale reason, and leaves `left_open` empty. Even
an otherwise settled item cannot use a stale reason to pass submission. Orphans remain explicit
reading rows. The queue returns functions holding any of these entries. One row can hold both a
`reason` and a `stale` one: the first is the variable's own, the second another variable's, saved
under what is this one's name now.

The name in the file changes only with an edit of that function: the followed reasons are written
under their variables' names in the same edit, undone and saved with it. Reading, checking and
reviewing write nothing. A name that a stale reason still holds is not free, so what follows to it
keeps its old name in the file until that reason is removed.

A `local:` reason is an orphan by the same path once the C has no local in that storage, or in
that named range of it. Where the C has the local, the reason stays as it is, named or not: it is
never moved or unverified. Two definitions given one name are listed as one item, under the first
one's key, and the other's reason is no orphan either.

The same rule holds for the other keys, which are identities too. A `global:` or `function:` reason
is an orphan once the reading has no such item: another global now covers the address, say, or the C
no longer calls the function. An item is listed settled or not, so naming what a key names makes no
orphan. A `step:` reason is an orphan once the form has no such step, done or not, for any name the
image exports the function under: an argument past a lower count, say, or every step of a function
that libc turns out to declare. Such an orphan is shown among the reading rows. A
batch that types an array gives no reason for the globals the array covers. Where the form cannot
be read (the image exports the function and has no measurement of it) nothing is said of its steps,
and where there is no C there is no reading and so no orphan. A `taken:` item goes once its part has
a source, so its reason is never called an orphan.

`reason: null` removes any reason saved for the function, whatever its key names, listed or not, at
any place in a batch. One for an unlisted key that has nothing saved is refused.

A new reason is taken for what is shown open and for nothing else: a reading item that is not
settled, and a step that is not done, has a form and is not `ready`. A settled item's refusal says
that it is settled: the parameters libc's declaration gives, for instance, have no reason and need
none.

In a submission the order of the edits does not matter for this. A reason is given before the
batch's other edits, so it may be listed after the one that settles its item, and it stays saved. A
reason for what only another edit of the batch opens waits for that edit. One whose key the batch's
edits take away is refused at the edit's path, wherever it is listed: leave it out.

A new reason on an orphan or moved key refuses through the same gate used by the GUI
and MCP `submit_function`, including dry runs. Re-read the current C, remove the stale
reason (`reason: null`) and write one for the variable's current key; one batch may hold
both, the removal first. A key the function does not have takes no reason.

What to do with a stale variable reason: remove **every** stale one the reading shows, orphans too,
and give a new reason to each variable that is still open. Do not take an old text over by its key:
the variable that has the name now may be another one, so read the C first. Removing or adding only
some reasons of a group does not bring back the others in the same submission; the gate still
refuses them as stale. A reason that the batch gives is of its variable, so where the batch forgets
one variable of a group the gate asks for that one alone. By hand, one edit at a time, a group
counts again as soon as its sizes are equal, so look at the rows that come back.

In a submission a `variable:` key means the variable of the resulting C, the one its dry run shows,
wherever the batch holds the reason. Naming a variable takes its generated key out of that C, so
the batch gives no reason for it, and removes the one saved before if there is one: the gate
refuses either left in place and says which. Where that variable shared its type and first use with
others, their reasons are stale with it and are removed and given again too. A `local:` key keeps
its meaning when the local is named, wherever the batch holds the reason. An edit that takes the
local out of the C makes a reason saved before an orphan, and one given in the same batch is
refused or an orphan: the submission is refused until the batch leaves it out.

Re-saving an unverified entry directly adds its fingerprint. “Returned once” means once
until that re-reading is saved: repeated reads do not consume the work, and reopening after the fingerprint
is saved does not return it again. The annotation file itself records verification;
there is no acknowledgement file, second state store, or query side effect.

`atlas-cli fill-reading-fingerprints` gives the reasons saved before fingerprints theirs, once,
in the project that is the working directory. For every `variable:` reason without one it reads the
function's current C by the same path and, where the key is in it, adds the fingerprint an ordinary
save would. A reason whose key is gone stays as it is, so its function comes back to the queue; a
reason that has a fingerprint, moved ones included, is not touched. `--platform` and `--library`
limit the files, and `--dry-run` writes nothing. It prints how many were filled, left as orphans
(each with its function and key) and already had one, and each function it could not read with the
reason; those stop nothing else, and the exit code is then 1. Files are written by the ordinary save,
held to check. A file that changed on disk after it was read is not written, nor is one the save
would change in any other way: `atlas-cli resave` writes it in the usual form first.

⚠ A name that had already passed to another variable before this ran cannot be noticed: the old
reason is then bound to the variable that has the name now, and is not returned.

Close the application and the MCP servers of the project first: one that read the files before keeps
the old text, and overwriting the file from there takes the new fingerprints away again.

`atlas-cli check` remains a form check and does not decompile, with a store or without one. It can
say that a key, a fingerprint, a reason and its source are well formed and that no key is there
twice; it cannot say whether a variable reason still has its variable, is followed or is stale. That
takes the C: open the function, or ask `function_steps` or `next_function`. The ignored atlas-app
store test `reference_variable_reading_reasons_still_mean_the_current_c` audits all
saved reasons but `taken:` ones from the committed reference HEAD against C in their exact images,
using the same reading path. It fails on orphan and moved reasons, not on followed ones, and prints how many are
unverified. Run it with `ORBATLAS_STORE=/path/to/your/store
RUSTC_WRAPPER= cargo xtask store-tests`; the store is read only, and absence of
`ORBATLAS_STORE` fails even if the reference has no variable reasons.
