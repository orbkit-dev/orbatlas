# Function image read audit (atl-107.14, slice 2, review round 1)

`Workbench::function_measured` selects the named image, or the selected firmware's
base image when `FunctionId.image` is absent. `code::measured_image` constructs the
single measured view used for that selection. An alternate starts with its own
identity and module, retaining only functions and structures recorded `only_in`
that image. Comparison metadata is not an alternate measurement. Base globals,
objects, kernel facts, relocations and caller runs are never copied into it.
Missing measurements remain missing; binary reads and annotations use its own
SHA-256. Shared exports can still be read from the binary without borrowing the
base export's prototype measurement.

The base view retains its existing measurements and answers, filtering out records
owned by alternate images. Reads carry this view in `Shown::InImage` even when the
API identity omits its image; the legacy editing resolver retains its base-only
`Shown` variants. Base NID xrefs retain
the existing corpus index and tagged per-caller run records. Alternate xrefs and
internal-function xrefs use the selected binary's existing instruction scan,
including calls, tail calls and address references. They report their own sites
only, with no measured caller run and no navigation target. Cross-image caller
corpora for alternates are not inferred from a base NID match.

## Function and address queries

| Atlas query | Workbench / resolution |
| --- | --- |
| `function_c` | Base NID aliases retain their measured addresses; explicit images use that binary's export table. `on_shown_function` → `shown_function` → `function_measured`; decompile the retained image view. Cache keys retain the full API identity and image digest. |
| `listing` | Same resolver; `code_lines`, `passed_along`, `exports_at` and `image_read` take the retained view. |
| `reading` | Same resolver; the C, evidence, labels, locals, globals, internal prototypes and open reasons use `shown.measured` and that image's annotations. |
| `call_card` | Same resolver for the calling function; `card` reads the call target's facts from `shown.measured`, and descriptions from that image's annotation file. Same-code augmentation is base-only; alternate cards cannot follow. |
| `listing_card` | Same resolver and `card` path as C; reads the selected image's assembly call. |
| `summary` | Same resolver; globals, stack protector, instruction effects, syscall facts, caller counts and reach cache use `shown.measured`. Same-code augmentation is base-only. |
| `type_card` | Same resolver; `type_described` uses `shown.measured`; public constant-family notes remain library choices. |
| `call_sites` | Same resolver validates the complete identity first. `Workbench::call_sites` chooses the base export index or `Code::image_call_sites` in the selected image, including internals. |
| `call_sites_at` | Omitted image: base `function_at`, then `call_sites`. Explicit image: `function_measured`, `function_around_of` in that view, `shown_function` validates the containing identity, then `call_sites`. No alternate navigation is enabled. |
| `kept_c` | Base corpus cache path unchanged. An explicit image is validated through the same resolver, then returns not found: system-library C has no persistent caller-corpus cache entry. |
| `kept_current` | Same resolver validates the identity; only corpus-image kept C can answer, otherwise not found. |
| `preview_url` | Explicit image: validates through `reading`, then encodes the complete identity. Legacy base URLs remain unchanged. |
| `preview_page` | An encoded identity uses `function_c` and `reading`; legacy site routes retain the generated base site. |

These guarded APIs return no alternate measurement. They retain slice 1's explicit
`require_base_image` refusal; their successful base-image controls and the unknown
image controls live in `tests/atlas/function_id.rs`:

| Atlas query | Scope retained in this slice |
| --- | --- |
| `token_menu`, `listing_menu` | Menus offer edits, sources and jumps. |
| `customize_form`, `split_panel`, `internal` | Local/internal annotation editing forms. |
| `image_structures`, `image_structure`, `field_type_size` | Annotation structure editing forms. |
| `steps`, `declaration`, `step_evidence`, `fill_in`, `carry` | Public names/ form and proposals. |
| `source_form`, `check_source` | Source forms and validation (slice 3). |
| `constant_family` (nested bind), `constant_argument`, `constant_headers`, `arg_values` | Constant editing/binding forms. |
| `trial`, `global_proposal`, `preview_edit` | Editing previews and proposals. |
| `result`, `pages_of` | Generated names/ declaration/manual material. |
| `follow`, `pointer_targets` | Navigation from a function context (slice 4). |
| `other_sides`, `code_comparison`, `platform_code` | Existing base function comparison/selection APIs. |
| `review_function_detail` | Existing review entry resolver; explicitly identified image still refused before lowering. |

## Queries without an image-bearing function context

| Atlas query | Image resolution |
| --- | --- |
| `functions`, `function_list` | Existing base library list; alternate enumeration remains slice 4. |
| `function_at` | Existing base-image navigation query; no image argument. MCP alternate reads use `call_sites_at` instead. |
| `touches`, `pointer_accesses` | Library/global targets from the existing base-only module-state/navigation APIs. |
| `next_function`, `next_function_after` | Existing queue; alternates remain graph-only, with their full identities retained. |
| `module_state`, `range_steps`, `range_detail` | Library base measurement, no function/image context accepted. |
| `layouts`, `layout`, `layout_steps`, `layout_proposals` | Library/public layout keys; no image argument. |
| `constants`, `value_rows`, `constant_set` | Library/public constant keys; no image argument. |
| `header`, `manual` | Generated library or page material; no function-image argument. |
| `versions`, `firmware_comparison`, `platform_comparison` | Explicitly labelled library/firmware/platform sides, each from its own measurement. |
| `library_find` | Previously completed base-library search job; no image argument. |
| `review`, `review_detail`, `pull_requests`, `review_functions` | Review/job/PR identities, each side opened separately; no caller-supplied function-image context. |
| `revision`, `project`, `notes`, `progress`, `history`, `unsaved`, `store_at`, `dump_at`, `nid_of` | Project metadata, inspection or hashing; no function-image measurement. |

Commands, submission, source validation and navigation retain their explicit-image
refusals. Read-only image annotation loading does not add a session write target.

## MCP counterparts

| MCP tool | API resolution |
| --- | --- |
| `function_c` | Optional `image` retained in `FunctionId`; `Atlas::function_c`; full-identity text cache. |
| `function_asm` | Optional `image` retained in `FunctionId`; `Atlas::listing`. |
| `function_steps` | Optional `image` retained in `FunctionId`; explicit images read `Atlas::reading` only. Base exports also use `steps`; internals have reading rows only. |
| `xrefs` | Optional `image` plus address sent to `Atlas::call_sites_at`; address containment and caller scan share that image. |
| `list_functions` | `function_list`; base-only enumeration. No image accepted. |
| `types` | `layouts`; public library layouts. No image accepted. |
| `globals` | `module_state`; base library measurement. No image accepted. |
| `next_function` | Same existing queue; no image selection accepted. |

## Regression checks and controls

- `image_view_retains_only_facts_of_its_image_with_base_control`: planted base
  globals, objects, kernel facts and caller relocations disappear from the
  alternate; the base control retains them. Only alternate-owned function/layout
  facts survive; an unknown image fails.
- `alternate_c_cannot_borrow_base_global_values_with_base_c_control`: synthetic
  cells C has no pointer-value comments in the alternate without a globals scan;
  the base C shows `/* → "vm.budget" */`, before and after the alternate read.
- `alternate_export_and_internal_read_their_image_with_dropped_image_controls`:
  alternate C, reading, listing, preview and the four read panels answer; dropping
  the image fails in the base. Card navigation and names/ steps still refuse.
- `alternate_image_read_tools_use_the_full_identity_with_dropped_image_controls`:
  MCP code/assembly/reading match the API; xrefs inside an alternate function
  returns its own nonempty callers, while omitting the image returns the different
  base answer at exactly that address. Unknown-image controls fail.
- `resolving_queries_reject_unknown_images_with_base_image_controls`: every
  recorded successful base query is checked against an unknown explicit image;
  enabled reads return not found, guarded APIs retain their image refusal.
- `base_function_read_panels_match_recordings_with_stale_controls` checks C,
  listing, reading, cards, summaries, types and call sites against the committed
  synthetic answers, with stale-revision controls. The comprehensive command
  replay also checks recording parity. No recording was edited.

The four `describe::tests::project` gate tests also retain the legacy measured-NID
alias control: an absent image uses its measured address and argument names, even
when the synthetic binary exports a different NID at that address. Explicit images
still validate their own export tables.
