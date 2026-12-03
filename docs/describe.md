# Describe one function without writing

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

This is one blocking request per function. The command opens the project through
the read-only application path, with persistent decompiler and cross-reference
caches disabled. It reads through `Atlas`: the C, addressed assembly, NID identity,
current declaration, type cards of types and fields used in the C, relevant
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

Stdout is the typed JSON answer. Every choice contains `value`, `confidence`
(from zero to one), and nonempty `evidence` with an integer `address` and exact
`instruction` from the supplied assembly (trimmed, excluding notes). The required
categories are `name`, `description`, `signature`, `parameters`, `return`, `errors`, `side_effects`,
`locals`, `internal_functions`, and `globals`. Empty arrays propose nothing in a
category. `signature.value` contains `return_type`, `parameter_types`, and
`variadic`. Each parameter has a zero-based `position` and choices for `name`,
`ty`, and `description`. Locals use the API's register/stack storage identity;
internal functions and globals use addresses. These last three categories are
annotations/ only. Unknown fields (including `ready`), missing fields, duplicate
fields, malformed JSON, invalid confidence, empty evidence, mismatched
instructions, and inconsistent signature parameters are refused with a reason.
A truncated, filtered or refused provider answer is also refused.

Stderr reports prompt, completion and total tokens and the provider's cache-read
(`hit_tokens`) and cache-write token counts. A missing metric is `unknown`,
distinct from a reported zero. Counts are provider reports, not local estimates.
See [OpenRouter's cache metrics](https://openrouter.ai/docs/guides/best-practices/prompt-caching).
Usage is printed even when the answer itself fails validation. Exit status is
zero for a parsed answer, one for a startup/provider/answer refusal, and two for
invalid arguments. No edit, save, job or readiness command is issued.

The answer deliberately remains a typed CLI struct until atl-107.1's
`Source::ModelReading` and atl-107.4's `submit_function` are available. No temporary
source or write gate is substituted. Mapping to `Edit::Batch` is deferred and
recorded in the task's questions file.
