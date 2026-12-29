# Describe a library or set

```sh
atlas-cli describe libSceExample --model <OpenRouter-model-id> \
  --branch models/example-run --worktree /path/to/new-worktrees \
  --author-email model@example.invalid --remote origin --limit 10
```

For PS5 13.60 in a project that also holds PS4, add `--platform ps5 --firmware 13.60`:

```sh
atlas-cli describe libSceExample --platform ps5 --firmware 13.60 --model <OpenRouter-model-id> \
  --branch models/ps5-run --worktree /path/to/new-worktrees \
  --author-email model@example.invalid --remote origin --limit 10
```

These optional selectors apply to both `--pass first` and `--pass doc`, and to `--dry-run`.
They use the same project-opening validation as MCP. An unknown platform or a firmware the
project does not need for that platform is refused, naming it. Omitted selectors retain the
usual starting platform and its first firmware need. Queue identities carry the platform and
firmware into model worktrees, reads and submissions. For interactive naming, register the
[PS5 13.60 MCP session](mcp.md#claude-code-setup).

The owner can instead select the models and escalation policy in a JSON file:

```json
{
  "model": "owner/default-model",
  "escalation_models": ["owner/second-model", "owner/third-model"],
  "tool_model": "owner/tool-model",
  "confidence_threshold": 0.7,
  "max_refusals": 3,
  "max_tool_calls": 16,
  "escalation_max_refusals": 3,
  "timeout_seconds": 600
}
```

Pass `--describe-config /path/to/describe.json` in place of `--model`. Replace the
example ids with the owner's OpenRouter model ids; no model is selected automatically.
The file requires `model`, `tool_model` and `confidence_threshold`; `escalation_models`
defaults to an empty list and the limits default to the values above. Unknown
fields are refused. Credentials belong only in `OPENROUTER_API_KEY`, never this file.

The ladder tries the default model, each `escalation_models` entry in order, and
finally the tool loop with `tool_model`. `--model` overrides the default;
repeatable `--escalate-through <model>` replaces the entire intermediate list in
flag order. `--escalate-with <model>` is retained as the final tool-model override.
`--confidence-threshold`, `--max-refusals`, `--max-tool-calls` and
`--escalation-max-refusals` override the corresponding settings for one run.
`--timeout-seconds N` overrides `timeout_seconds` (a positive integer, default **600**).
This global limit covers each HTTP request and its response body, for dry runs,
typed rungs and every tool-loop response. Slow reasoning models can use a larger
limit. Timeouts report the configured limit; a response over 4 MiB reports a size
error, and other body-read failures report a read error.
Flag-only runs remain supported: without a file the confidence threshold is zero,
there are no intermediate models, and the final tool model is optional. Configuring
intermediate models requires a final tool model. The JSON file can also supply the
model for a single-request dry run; dry runs do not execute the ladder.

Describe defaults to `--pass first`: names, signatures, parameter names and types,
locals, internal functions and globals. Its typed answer has no documentation fields;
legacy answers with descriptions, parameter prose, return prose, errors or side effects
are refused. The converter never emits documentation edits, including descriptions on
internal labels. One recursive batch policy checks both converted typed answers and
native tool submissions before the ordinary gate, including whole-entry copies.

Model naming uses `snake_case` for internal functions, locals and parameters,
`g_snake_case` for globals (for example `g_ime_dialog_context`), and `SceXxx`
PascalCase for structures (for example `SceImeDialogContext`). Public names
(functions and exported objects in `names/`) come from the platform and are outside
the rule; they stay untouched. A person's names are never checked. An identifier
whose spelling is unchanged from a person's prior entry is also exempt, including
when a model changes its prototype or type. The edit retains its ordinary sources:
a `Label` edit can record `ModelReading` for both the kept name and the new prototype.
The first-pass and escalation system prefixes carry the same
[model-rules.txt](../crates/atlas-cli/src/model-rules.txt) text that MCP serves as its
initialize instructions. Documentation prompts carry it too. The ordinary submission
gate checks identifiers backed by `Source::ModelReading` in changed entries and
returns structured choice issues with the item, rule, source and a conforming
suggestion where one is mechanical. Both typed and tool submissions use that gate.

The documentation audit covers `manuals::page`, its FreeBSD and cross-reference readers,
and the header generator's `doc_block` and `return_paragraphs`: function and parameter
`doc` (`Doc`), `returns_doc` (`ReturnsDoc`), `errors[].text` and `errors[].name`
(`Error` and `ErrorName`), `freebsd_page` (`FreebsdPage`), `carry` and its paragraph/error
selections (`Carry`, `Paragraph`), and `see_also` (`SeeAlso`). All are refused, as are
`Take`/`TakeThere` copies that can import them and `Label` descriptions in annotations/.
There are no dedicated side-effect or example fields or edits in the current names
schema: such prose belongs to the blocked documentation or carried sections; the typed
schema also refuses `side_effects` and `examples`. Names, parameter names/types, return
types, arity, structure and constant declarations remain first-pass choices, including
their generated synopsis, return-value lists and evidence. The manual's library/image,
firmware history and provenance come from measurements or these declarations; private
`note` fields are not published as function documentation. The site uses this same
manual, and header comments use the documentation fields listed above.

The documentation step kinds come from `atlas_api::words::manual_sections`, the same
section-to-step mapping used by the GUI's manual and material selection. Describe keeps
no separate list: adding a documentation step there also applies the first-pass policy.
Leave `step:doc`, `step:errors`, `step:see_also` and any other open documentation steps
in `open_items` with the exact sourced reason `"documentation pass"`. An internal function's description belongs to its
`function:<address>` reading item; leave that item open with the same reason. These
ordinary `ReadingOpen` edits keep the items open and show the reason in review and the
step notes. Both rungs compare reasons using the store's normalization: leading and
trailing whitespace is removed, while case and interior whitespace are preserved.
They refuse any explicit documentation reason that does not store as `documentation pass`.
Removing the reason makes the ordinary submission gate refuse
the open doc item. Every reason carries the choosing model's `ModelReading` source, as
other choices do.

A saved reason for a variable, a local, a global, a function or a step can go [stale](mcp.md#variable-reasons-and-changed-c), also through
the answer's own names and types. A typed answer cannot remove a reason, so the converter does,
for a function that has one saved: it previews the batch through the ordinary gate and puts first the removal of every such
reason the resulting C shows as orphan or moved. A reason the answer gives under a moved key
replaces the old one, and an item left without a reason is refused as any other. An unverified
reason is not removed: the answer confirms it by giving a reason under that key again, or the
gate refuses. The tool rung removes reasons itself (`reason: null`).

Run the second pass explicitly with `atlas-cli describe --pass doc <library|set>`
and the same model, branch, worktree and publication options. It inspects only the
committed `main` branch of `--project`, using `git archive` through the application's
project reader. HEAD on another branch, unmerged model commits and dirty working files
cannot make a function eligible. `--base` must be `main` in this pass. The run pins that
commit, and a later batch refuses if the accepted branch has moved. The source checkout
stays on its branch. This does not fetch or merge the reference automatically.

A function is selected only when its name, arity, return type and every parameter
step are done in that reference, and at least one documentation step remains open
with exactly `documentation pass`. Completed documentation and steps left open for
another reason are protected. A function with a stale reason of any kind (orphan, moved or
unverified) is skipped when the run reaches it: this pass may not change it and the gate would
refuse every answer. Its reason in `skipped` names the keys; the first pass, MCP or the GUI mends
them. It does not count to `--limit`, and its C is not read when the limit ends the run before it.
Functions that fail selection appear in `skipped`
with their identities and reasons. The pass reads the reference's public function
list, including functions whose code reading is already complete; it does not depend
on the first pass's incomplete-reading queue. A set still restricts work to its members.
Only member libraries are enumerated for documentation; targeted discovery retains
unavailable members and diagnostics for reached images. An unrelated library measured only
at another firmware cannot stop a documentation run.
Internal functions have no public documentation steps and are outside this selection.

The documentation prompt has a separate fixed prefix and a separate typed schema.
Its context includes the accepted declaration (name, signature, parameter names and
types), code, assembly and the same value-only callee projection as the first pass.
The optional `description` and `returns` fields are sourced text choices;
`parameters` contains only `position` and a sourced `description`, and `errors`
contains choices with `{ "code": "...", "description": "..." }` values. Required
arrays can be empty. `open_items` carries sourced replacement reasons, including for
SEE ALSO when no related page can be established. Confidence and instruction evidence
use the same checks as the first pass. Doc dry runs are refused because they would
not establish committed-reference eligibility.

One recursive policy checks typed batches and native tool submissions. Only
`Doc`, `ReturnsDoc`, `Error`, `SeeAlso`, `Carry`, `Paragraph` and documentation
`ReadingOpen` edits for this function's selected steps are allowed. Sections map back
to the shared manual-section definition. Name, signature, parameter type, arity,
structure, constant and annotation edits, whole-entry copies, error-name changes,
FreeBSD rematches and ready are refused, including inside nested batches. A person's
open documentation step cannot be changed even when another step selects the function.
Every selected deferral must be removed or replaced before submission: the typed
converter clears omitted reasons, and tool submissions must explicitly clear or
replace each key in `documentation_items`. An unfinished step then reaches the ordinary
gate without its old exception. It needs a new sourced reason other than exactly
`documentation pass` after the same store normalization; that deferral cannot be
written again by padding it with whitespace. The same ladder,
refusal feedback, tool loop, journal, per-function commit, model-run trailer and
review path handle both passes. Merging the doc batch is acceptance; ready remains
the person's choice.

A typed answer's function confidence is the **minimum of all its choices**, including
nested choices and explicit open-item reasons. A weak choice must not be hidden by
averaging it with stronger ones in the same atomic batch. Below the threshold the
whole answer is discarded before conversion or submission and the next rung starts.
Equality passes the confidence check. Nothing from a lower rung's messages, answers
or refusals enters the next rung's conversation; it reads its own function context.
Each typed rung gets a new refusal counter. If no rung accepts, the function is
reported failed, no choices are saved or committed, and the run continues.

The target is a measured library or a function set from `sets/`, given as a name or
`sets/<name>.list`. For the first pass, a set selects its targets and their transitive callees
within the project's libraries through the same application queue as MCP `next_function`.
Returned work in that closure comes first, then pending callees bottom-up, then targets.
Recursive components stay together; a shared callee appears once. Set entry order breaks ties
where dependencies allow, including the final targets. Library, set and explicit-function
selectors share MCP's queue: a reading is skipped when `Reading::may_submit` holds, meaning
every open item has a nonblank reason or every item is settled. Its callers can then advance.
The function comes back only when the owner returns it in review with a comment; returned
work stays first. Library targets still include every internal function. Set entries absent
from the selected platform or firmware appear in `skipped` without stopping available work.
The shared queue answer carries `counts`: `pending_candidates` is the number of unreturned
functions not yet ruled out by this query, and `returned` counts returned identities once,
including unavailable returns. Their sum is an upper bound on remaining work. `pending` is
exact when known and `null` when later candidates would need their C read; candidates may
already be settled or unavailable. `total` counts enumerated identities, including settled
and unavailable items, with no guess for unenumerable images. These counts cover a set's
closure or the whole requested library, including the answered group. The run cursor removes
attempted graph identities from counts, retaining unavailable diagnostics. Exhaustion leaves
zero pending candidates; unavailable returns can remain as diagnostics.
The queue loads only libraries reached from those targets at that session's platform and
firmware. A reached library unavailable there keeps its concrete reason in `skipped`;
an unrelated library measured only at another firmware does not block the run.
Ordinary work stays on the selected session. Other platforms and firmware contribute only
their own returns on a target or reached callee, together with those returns' dependency
closures and recursion groups; unrelated returns introduce no work there.
Explicit dry-run functions use the reading tools' identity validation and refuse unknown
libraries, exports and internal starts with an error naming the entry before any model request.
Unknown targets and malformed sets are refused before sending a request. `--project <dir>` selects the source
project; `--base <branch>` defaults to `main`. Choose an unused branch prefix
and worktree directory: each new batch uses `<prefix>/<number>` and
`<directory>/<number>`. The source checkout stays on its branch.

The loop asks the application's `next_function` queue, reads returned work from
the source project's review session, and sends one fresh conversation per
function. A run-local attempted-identity cursor advances past refused or still
open functions without changing their reading or review decisions. The same
byte-identical system prefix starts every request. Messages, raw answers, confidence
and answer evidence from earlier functions are never replayed. A caller's independently
built context includes its callees' accepted choices, including existing sourced
descriptions read from the batch worktree. Public and internal callees use the same
value-only `choices`
projection: field identities and accepted names, prototype parts, descriptions and types.
Sources determine eligibility and are excluded from this projection, along with generated
header/manual text, confidence and raw answers. Those entries are marked as model work
from this run, not yet reviewed; acceptance by the submission gate does not mean owner
review or readiness.

Every per-function context also carries `callers`, projected from the same API call-site list
the GUI and MCP use. It retains the **first 3 sites per source** in index order (image, then
address), with each source's full `total` and the count of images `not_run`. A site carries
the caller's name/start, export `nid` where known, image, call address, navigable function
identity where available, and measured `record`. Export callers keep the GUI's names/ or
existing known name, else their NID; internals use their image's annotations/ labels, else
`fn_<start>`. A reached record retains
argument writers and widths, address/zero flags and result use; an unreached site retains
its reason. No unrecorded numeric argument values are inferred. Full lists and image
diagnostics remain available through MCP `xrefs`, by `function` or `address`.
This context adds no caller code, token trees, source citations or prior conversations;
the compact encoding and synthetic 16 KiB context budget remain checked.

Every typed answer is converted by the same batch converter as `--dry-run`, then
submitted with the chosen model id through `Atlas::submit_function`, the request
behind MCP's submission tool. A gate refusal becomes the next user message in the
same conversation, following the model's exact answer. Its JSON is identical to
MCP's `structuredContent`: every missing item and refused source keeps its identity,
shared GUI label, source and reason. The corrected whole answer goes through the
same converter and gate again. Only this function's conversation grows. Queue entries
marked `not_answerable` are skipped with their identities and reasons. The report lists in
`unread_pull_requests` each pull request with returned functions that could not be read.

`--max-refusals N` counts gate refusals per function at each typed rung and defaults
to **3**, allowing an initial submission and two corrections before spending more calls requires an
explicit larger limit. At the Nth refusal, the function is reported in `escalated`
with its identity, refusal count and last structured refusal; nothing of that
function is saved or committed. The next rung starts a fresh conversation, or the
run advances if the ladder is exhausted. `--limit` still counts functions, including
escalations, rather than model calls. Provider, malformed-answer and conversion failures are reported
in `refused` and advance to the next function without retrying. Dry runs remain one
request and do not accept `--max-refusals`.

`--escalate-with <model>` selects the final rung, which retries the function in a
new tool conversation.
No message, answer or refusal from its typed-answer conversation is carried over.
The escalation system prefix is separate and byte-identical across functions; the
function context is the final initial message. Native OpenAI-compatible `tools` and
`tool_calls` use the same ureq OpenRouter transport. Tool-call ids are preserved and
MCP structured results are returned unchanged as JSON tool-message content (read-only
results retain their MCP content and paging metadata).

The in-process MCP server supplies and dispatches its read-only tools plus
`submit_function`, using its ordinary write-permission check. Describe grants this
session write permission because the run explicitly requests model submissions.
Submission is restricted to this function and the escalation model id. The gate
applies the same sourced batch; the describe coordinator then performs the existing
journalled save and commit. Interactive `atlas-cli mcp --rw` continues to save accepted
submissions itself. There is one submission implementation and one describe persistence
path. Each model gets its own batch sessions and author identity.

The same tool accepts optional `dry_run: true`, including without write permission.
It returns the ordinary gate's acceptance or structured refusal, plus the pending
`function_c` text in `c` and `function_steps` projection of the resulting reading.
Preview prototype edits before naming their new locals, then submit the corrected
whole batch with `dry_run` omitted or false. A dry run writes nothing and does not
finish the function or trigger the coordinator's save/commit. It counts as a tool
call; a refused preview counts toward the tool refusal limit.

`--max-tool-calls N` defaults to **16**, enough for several inspection calls and a
submission while bounding an unproductive model. It counts individual calls, including
multiple calls in one assistant turn and refused calls. `--escalation-max-refusals N`
defaults to **3** and counts tool errors independently of the typed-answer refusal
limit. At either bound the report records the function as escalated and failed,
including the reason, tool-call count, refusals and per-response usage. No choices
are saved or committed for it; the run advances. Provider failures, malformed tool
turns and text answers without a submission also end that escalation. Both tool-loop
limits require `--escalate-with` or a configured `tool_model` and are unavailable in dry runs.

Accepted choices are saved and committed through `model_batch::Batch::accepted_with_run`:
one function per commit, with the model's author identity and the ordinary
review/commit gate and hooks. Models never set ready. `--functions-per-batch N`
defaults to 50. A full batch or the end of the run publishes its branch to the
explicit remote and opens a PR through the existing batch coordinator. A limit
counts attempted functions, including refusals, and finishes any partial batch.
No PR is opened for an empty batch. A failed save, review or commit restores exactly the
function's written files and index entries to HEAD, including generated FreeBSD pages;
new files are removed. The function is reported as a persistence failure and the run
stops because its App may still hold the failed edits. Publication failures also stop,
retaining any completed commit and earlier results.

A function commit includes only the names/ and annotations/ files with accepted edits
before Save. Ordinary Save also refreshes `external/freebsd-man/` (ATL-36), even for
annotation-only edits. Describe restores any other journalled save/regeneration changes
to HEAD after review and the commit gate validate the complete saved tree, before
staging, and names those paths in that acceptance's
`excluded_files` report field. A clean save omits that field. Later functions therefore
start with a clean worktree; refreshing stale external data remains separate work.
Unrecognised working-tree or index changes refuse persistence and name the files.

Each function commit preserves its choosing model in `Model` and in a single
`Atlas-Model-Run-v1` trailer containing compact JSON: `model` and ordered `escalations`.
Each earlier rung names its model and either its confidence and threshold (decimal strings),
or its refusal count and short labels of the last refusal's items. The trailer carries no
API key, raw response, usage or quoted source. The per-function review reads this from git
after the run report is gone, shows the choosing model, and shows each escalation and reason.
Without an escalation it shows only the model. Older commits without the trailer keep that
model-only display; malformed v1 trailers refuse review. Ordinary corrections retain the
latest model submission's provenance, and another model submission replaces it.

Before opening a new batch, startup enumerates every existing worktree under `--worktree`
and recovers its journal, including later batches from an interrupted run. It refuses
staged, unstaged or untracked changes outside those journals, naming the files in
`worktree_refusal` and leaving them intact. It never checks out or cleans the owner's
source checkout. A write-ahead journal in the model
worktree's Git metadata identifies each data write and temporary file. After a kill,
startup restores an interrupted function to HEAD, or keeps its complete commit if Git
already made it. Recovery first verifies every dirty file and index entry against the
journal or HEAD; later owner changes refuse recovery without altering any files. An
existing destination still needs an unused branch/worktree destination after recovery;
resuming batch handles remains outside this slice.

Stdout is the final JSON run report: `model`, `accepted` (identity, commit, accepting
model and usage), `refused` (each failed attempt's identity, answer error or structured submission
refusal and usage), `escalated` (identity, typed refusal count, last typed refusal, escalation model and
tool-loop outcome), `skipped`,
`functions` (each identity, ordered `rungs`, and `failed`), `pull_requests`, `error`,
and `worktree_refusal`. Each rung names its model and `typed` or `tools` mode,
per-response usage, and an escalation reason: `low_confidence` records confidence
and threshold; `refusals` records its count and last structured gate refusal.
Answer failures and the final tool outcome are retained on their rung. A function's
`failed` is false only once its acceptance was committed. `escalated` retains the
legacy refusal-bound entries; `functions` also includes confidence escalations.
A corrected function can appear in both
`refused` and `accepted`; together these retain usage for every response. Usage is the provider's JSON
usage object; `null` means unavailable. An escalation acceptance carries the array
of its tool-loop response usage objects; its outcome retains this array even on failure. Stderr also prints the token/cache report
per response. Refused answers do not change the process's success status when
the loop completes normally. Startup/run failures exit one; invalid arguments
exit two. The API key comes only from `OPENROUTER_API_KEY`, as below.

Optional `open_items` in a typed answer gives each unresolved item's exact key
from context and a sourced `reason` text choice. The ordinary gate checks these
reasons; they permit submission while leaving the items open. Omitting a needed
reason refuses the submission. Context includes the reading and the steps with
their stable keys. In both passes and the initial escalation message, `c` is one
plain string of unfolded decompiler lines, with Ghidra built-in integer types
spelled as accepted C types (`int4` → `int32_t`, `uint8` and `undefined8` →
`uint64_t`), through the same renderer as MCP `function_c`. Other types and
pointer syntax are retained. `assembly` is plain text with lines
`0x<address>  <instruction>`. The instruction text uses the same renderer as the
evidence gate, preserving operand spelling and spacing. For comparison, both the
quotation and listing text use one renderer that collapses whitespace runs to one
space and trims the ends. Meaningful comments and argument/SDK-gate notes remain
plain text outside instruction evidence. `image`
names the evidence image; `choice_marks` deduplicates subject/value records with
each explicitly stated origin (`said.kind` and `said.words`) without GUI glyphs.
Missing `said` means unknown provenance, never a decompiler default or acceptance.
An unmarked occurrence is merged into the same subject/value's stated origin when
available; distinct explicit origins remain visible. `code_details`, when present, retains
warnings, banners, merged-variable identities, passed-along arguments and zero-based
C-line instruction links. Reading needs, step states and their open reasons remain
the authority for what is unresolved. Other context fields retain their semantic
API data. Public MCP tools keep their existing output shape; `function_c` and
`function_asm` already return plain text, including when called during escalation.

## Describe one function without writing

In a project, run:

```sh
atlas-cli describe --dry-run libSceExample <NID-or-fn_address> --model <OpenRouter-model-id>
```

`--project <dir>` selects a project explicitly. Set `OPENROUTER_API_KEY` in the
process environment using your usual secret manager. The command accepts no key
flag or key file and never prints the key. It sends firmware context to
[OpenRouter's chat completions endpoint](https://openrouter.ai/api/v1/chat/completions),
as allowed by the owner on 2026-12-02 and selected on 2026-12-03. Choose the model
explicitly; there is no benchmark or automatic model selection.

This dry run is one blocking request per function. The command opens the project through
the read-only application path, with persistent decompiler and cross-reference
caches disabled. It reads through `Atlas`: the C, addressed assembly, every NID exported at its
start (including aliases), current public declaration or internal annotations,
type cards of types and fields used in the C, relevant
argument/return layouts, and saved descriptions of known call targets. Calls used
only as function pointers are excluded. Callees with no accepted choices are not
promoted from guesses; unavailable libraries are identified as unavailable.
Sourced description, return-value and error fields are included even before a
public name is known. Unsourced fields and unaccepted proposals are excluded.
Acceptance is separate from readiness: a callee need not be ready to provide its
accepted choices.

The first message is a byte-stable system prefix: instructions, an empty fixed
ordered tool list (this request offers no tools), ABI conventions, an empty fixed
structure list (no SDK structure is assumed), and the committed output schema.
Project-specific types and layouts remain in the final user message with the
function context. Nothing dependent on the function, model, clock or project
enters the prefix. This allows provider prefix caching; it does not guarantee a
cache hit or pad a request to a provider's cache threshold.

Stdout contains `answer` (the typed JSON answer) and `batch` (the pure
`Edit::Batch` conversion, with the removals of stale reasons first). Every choice contains `value`, `confidence`
(from zero to one), and nonempty `evidence` with an integer `address` and an
`instruction` from the supplied assembly (excluding the address column and notes;
whitespace runs collapse to one space and ends are trimmed for comparison). The
first-pass required categories are `name`, `signature`, `parameters`,
`locals`, `internal_functions`, and `globals`. Empty arrays propose nothing in a category. `signature.value` contains `return_type`, `parameter_types`, and
`variadic`. Each parameter has a zero-based `position` and choices for `name` and `ty`.
Locals use the API's register/stack storage identity;
internal functions and globals use addresses. Globals require an explicit positive byte
`size`; internal functions require `parameter_names` choices in signature order.
Locals, internal functions and globals are annotations/ only. Unknown fields (including `ready`), missing fields, duplicate
fields, malformed JSON, invalid confidence, empty evidence, mismatched
instructions, and inconsistent signature parameters are refused with a reason.
A truncated, filtered or refused provider answer is also refused.

Stderr reports prompt, completion and total tokens and the provider's cache-read
(`hit_tokens`) and cache-write token counts. A missing metric is `unknown`,
distinct from a reported zero. Counts are provider reports, not local estimates.
See [OpenRouter's cache metrics](https://openrouter.ai/docs/guides/best-practices/prompt-caching).
Usage is printed even when the answer itself fails validation. Exit status is
zero for an answer converted to a batch, one for a startup/provider/answer refusal, and two for
invalid arguments. No edit, save, job or readiness command is issued.

The conversion uses the ordinary public edits for a public function and annotation
edits for locals, internal functions and globals. An internal input's own proposal
becomes an annotation label and prototype; its documentation stays open for the later
pass. Every sourced edit cites `Source::ModelReading` with the requested model, the image read, and the
validated address and quoted instruction. Public function names use `FunctionName`,
whose ordinary gate checks the NID and deliberately takes no source.

The API takes one source per edit. Conversion refuses multiple evidence instructions
per choice or differing evidence for choices combined in one edit, rather than losing
evidence. Such combined choices are a local's name and type, a helper's
name/prototype/parameter names, and a global's name/type. All choices
for an internal input's own label share one source. A public function's variadic
signature gives `Edit::Variadic` in place of the count, and needs one parameter at least before the
variable list; the gate refuses it for a function not measured variadic. An internal function's is
refused, since annotations/ holds no variadic prototype. Confidence remains in `answer`; it is
not a readiness judgement. The batch is constructed without keeping any of it: at most it is
previewed, to find the stale reasons to remove. Submission,
ordinary gate validation and acceptance are performed only by the loop through
atl-107.4's `submit_function`.
