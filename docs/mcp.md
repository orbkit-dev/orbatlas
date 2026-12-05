# Reading a project with a model

`atlas-cli mcp --project /absolute/path/to/orbdata` serves a read-only MCP connection over stdio.
It opens the project's starting platform and firmware, with the same store, pinned tools and Atlas
queries as the desktop. Build it with `cargo build -p atlas-cli`; the executable is
`target/debug/atlas-cli`. Set `ORBATLAS_STORE` or configure the store as described in
[the project file guide](project-file.md). Missing project, store or pinned tools are reported on
stderr and exit with code 1; malformed CLI arguments exit with code 2.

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

This MCP server is currently read-only. There are no editing or saving tools; neither project
nor store is written. Cross-reference and decompiled-C disk caches are disabled; C is cached in memory for the
server's session and discarded at exit.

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
| `next_function` | alternatively `libraries` instead of `library` | `next_function`: returned function with PR/comment, or the next recursion group; `nothing left` on exhaustion |
| `list_functions` | optional `query` | `function_list`: grouped functions, names, NIDs, progress and evidence |
| `function_c` | `function` | `function_c`: C lines made by concatenating their unchanged tokens |
| `function_steps` | `function` | `steps` and `reading`: the GUI's names/ step rows and reading items, using its shared text functions |
| `function_asm` | `function` | `listing`: unchanged line tokens, including their instruction addresses |
| `xrefs` | `address` | `function_at`, then `call_sites`: incoming call sites of the containing function |
| `types` | none | `layouts`: API structure layouts and evidence |
| `globals` | none | `module_state`: measured candidate ranges of global data |

`function` is the identity returned by the API: an export's NID or `fn_<address>`, rather than its
display name. `address` is a string, either decimal or `0x` hexadecimal, preserving all 64 bits.
The non-code tools return pretty-printed API JSON, without inventing facts. The API's limits,
unknowns and refusals remain visible; `types` lists API layouts, and `globals` lists measured ranges,
rather than claiming a complete C type system or a complete inventory of variables.

`next_function` takes either `{"library":"libSceTiny"}` or
`{"libraries":["libSceTiny","libSceTinyCaller"]}`. It first answers a function returned by the
owner, with its unchanged comment and pull request. Then it answers incomplete functions bottom-up:
internal leaves before callers, recursive components together, exports last. Ties use addresses;
identities carry platform and firmware. Complete readings are skipped unless returned. Unknown
libraries refuse. The describe harness calls this query between conversations; asking it repeatedly
without settling the current function returns the same work.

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

Every tool accepts `start_line` and `end_line`: 1-based, inclusive, at most 200 lines. Defaults are
1 and `start_line + 199`. The text begins `Lines <start>-<end> of <total>`. MCP `_meta` also carries
`total_lines`, `start_line`, `end_line` and `next_line` (null at the end). Request the next range to
continue. A range beyond the end is empty; reversed, zero and oversized ranges are refused.
JSON pages may split an object: concatenate their bodies before parsing JSON.

For example, `function_c` arguments:

```json
{"library":"libSceTiny","function":"fn_550","start_line":1,"end_line":80}
```

The protocol supports `initialize`, `notifications/initialized`, `ping`, `tools/list` and
`tools/call`, with MCP version negotiation (2024-11-05, 2025-03-26, 2025-06-18, 2025-11-25).
Unknown versions negotiate 2025-11-25; the client decides whether it can proceed.
Frames are newline-delimited JSON-RPC 2.0, capped at 1 MiB per input message. Replies are flushed
immediately. Notifications have no reply, EOF ends the session, protocol errors are JSON-RPC
errors, and API refusals are tool results with `isError: true`. Calls run sequentially; cancellation
notifications do not interrupt an in-flight decompilation.
