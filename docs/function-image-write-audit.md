# Function image identity audit — ATL-107.14 slice 3, round 9

The write boundary is the full `SubmitFunction.function` or the full identity in an ordinary
`Edit`. `requests_in` carries the submission image beside public layout keys; `Req::InImage`
retains it until execution. A layout key identifies a public choice, not a binary. Parsing one
returns `(library, nid)`, never a `FunctionId`. Nested edits with their own identities must still
match the full submitted identity. `submission_matches` exhaustively matches `Edit`; there is
no wildcard for a new variant to inherit.

## Write paths

| Path | Image retained from |
| --- | --- |
| API submit, every function/annotation edit | `SubmitFunction.function` and each edit's full identity, compared before lowering. |
| Public layout edits (structure, field, split, merge, binding, add/remove field, opaque/unsure, FreeBSD layout, move to Structures) | Submission image beside the layout key, through lowering, proposal lookup, measurement/source checks and execution. Standalone layout commands/source forms take the owner image from the layout measurement. An omitted submission image remains a base selection; it never falls through to that measurement-based default. |
| Ordinary function/annotation commands | `edit_context`, `Req::InImage`, `run::function_id`; public forms use `on_edit_function`, annotation forms use the once-resolved `on_edit_shown`. |
| Gate differences and provenance | Full submission identity and exact annotation path; sources use Save's persisted-source validator over complete documents and firmware measurements. No identity is recovered from a choice key. |
| Save | Registered annotation path/image header and complete names measurements, including every firmware covered by an entry. Save has no function-selection parameter and never uses a diagnostic's identity to choose a write target. |
| Check | Annotation header/path and each entry's measured image/version scope; shared persisted-source validator. |
| Review ordinary entries | `Addresses::at/export` and `identity_in_store` over complete and selected-image measurements; unresolved entries retain that measured image in their fallback identity. |
| Review model submissions | Commit `Image:` metadata, independently of whether platform/firmware comes from metadata or an inferred legacy context. Only an absent `Image:` means base. |
| Model batches | `submitted_function` retains the requested identity in commit metadata. Annotation ownership verifies the exact path/digest and calls `identity_in_store` with the selected image. Public names ownership compares the library/NID because the format has no image key; commit metadata retains the submission image. |
| Annotations | Session documents keyed by exact path, image path/digest inside each document; editing scopes retain that exact document key. Address/storage keys are interpreted only in that document. |
| MCP submit | JSON `image` retained in `FunctionId`; the same gate, followed by ordinary Save. |
| CLI typed conversion / describe loop | The context/queue/return's full `FunctionId` is cloned into edits, submission and acceptance. No identity is synthesized from a choice/layout key. CLI dry-run is read-only and its legacy positional identity is explicitly base. |

Layout/proposal caches omit image in their keys. `editing_image` now sets them aside and restores
them on success or refusal, just like its other measurement-dependent caches.

## Remaining non-test base constructors

The following inventory covers every remaining `FunctionId::base` call in atlas-app and atlas-cli
source, excluding `#[cfg(test)]` bodies and test modules. Symbols are used instead of unstable
line numbers. These constructors do not lower an alternate-image write.

| File / symbol (calls) | Why base is certain, or why this is a deferred read path |
| --- | --- |
| `api/mod.rs::rows` (1) | Base library rows for legacy constant bindings and library lists; no function-image request. |
| `api/mod.rs::internal_list` (1) | Base-only internal list; slice 4 navigation/queue work. |
| `api/atlas.rs::range_detail` (1) | Library-wide module-state query has no image selector. |
| `api/atlas.rs::function_at` (1) | Legacy base address navigation. Explicit-image MCP xrefs instead uses `call_sites_at` and the selected-image resolver. |
| `api/atlas.rs::pointer_accesses` (1) | Library-wide base pointer scan; no image selector. |
| `api/atlas.rs::find_inputs` (1) | Base library Find read job; slice 4 list/navigation scope. |
| `api/atlas.rs::needs_of` (1) | Read-only dependencies displayed for cross-platform copies; those copies reject explicit images. |
| `api/atlas.rs::take` and `take_there` (2) | The only remaining ordinary write-side base constructors. Their callers `take_requests` / `take_there_requests` call `require_base_image` on the original identity before lowering it. Model submissions reject copies before requests are made. |
| `api/atlas.rs::library_list` (1) | Base library function list; slice 4. |
| `api/code.rs::callee` (2) | Jump targets; original identity passes `require_base_image` first. Alternate C offers no jump target in slice 3. |
| `api/code.rs::listing` (2) | Jump targets filtered out for explicit images; slice 4. |
| `api/code.rs::followed` (1) | Legacy navigation guarded against explicit images by `Atlas::follow`. |
| `api/code.rs::card` (1) | Initial read projection; same-library image-aware call-card callers retain the caller's explicit image on the returned callee; foreign cards have no navigation. No write request uses this intermediate identity. |
| `api/constants.rs::argument` and `argument_row` (2) | Base constant-list rows; argument and nested binding forms retain explicit-image guards. |
| `api/function.rs::opens` (1) | Evidence jump destination for the base caller corpus; navigation is deferred to slice 4. |
| `api/header.rs::declarations` (1) | Public library header read; no image request. |
| `api/next_function.rs::queue_groups` and `take_not_answerable` (2) | Base-only answerable vertices, and legacy base return ids matched against alternate graph-only vertices. Full explicit-image returns remain separate; queue identity/navigation work is slice 4. |
| `compare.rs` firmware/platform rows and code (4) | Read-only comparisons of labelled firmware/platform base sides; explicit function images are guarded before entry. |
| `globals.rs::returned_of` (1) | Base module-state range read; no image selector. |
| `globals.rs::touches` (2) | Base module-state touch/undecoded read rows; no image selector. |
| `notes.rs::in_names` (1) | Library notes listing, no image request or measurements. A later write must supply its full command identity. |
| `same_code.rs::opened` (1) | Base-only same-code evidence navigation; image-aware readers do not augment alternates from this corpus. |
| `workbench/list_and_jumps.rs::shown` (1) | Explicit legacy base entry point. Image-aware writes call `shown_function` before projecting measurements and retain that resolved `Shown`. |
| `xrefs.rs::call_sites` (2) | Base corpus navigation rows. Alternate xrefs use the selected binary's scan and expose no navigation destinations. |
| `tiny.rs::image_reads`, `constants` (two calls), `review` (4) | Synthetic fixture/recorder inputs deliberately selecting base functions, not production identity recovery. The alternate fixture ids are explicitly constructed with `in_image`. |
| `atlas-cli/src/describe.rs::run` (1) | Positional `--dry-run` preview, read-only, with no image argument. Live describe uses queue/return identities without reconstruction. |

Outside these two crates, the only non-test base calls are `atlas-fake::spike::f` (the explicitly
base spike fixture) and `atlas-fake::apply`'s label-description replay target. Fake command and
submission entry points require base images before replay; an unrecorded explicit-image write
is refused. No UI production path calls `FunctionId::base`.

## Other identity construction

| File / symbol | Origin of the image |
| --- | --- |
| `api/run.rs::function_id` | Explicit optional image received with the request; also used by move-to-Structures and layout-owner replies. |
| `api/mod.rs::layout_identity` | Standalone layout commands/forms without a request image use the layout record's `measurement_owner` and the complete library measurement, never a key-only base assumption. |
| `api/mod.rs::on_image`, `api/atlas.rs::call_sites_at` | Explicit requested image in a temporary `in_image` selector; empty function is only a selector for resolving the measurement. |
| `api/structures.rs::view` | Structure context's full identity, with only the user's function NID changed. |
| `code.rs::resolve_identity` | Selected measured image, or absent image for the legacy base request. Complete export metadata and selected binary resolve the NID/address together. |
| `commands/review/entries.rs::Addresses::at/export` | Selected annotation/entry measurement, even when lookup fails; fallback does not discard the image. |
| `commands/review/mod.rs::model_function` | Parsed `Image:` commit field, now retained through all context fallbacks. |
| `workbench/saving.rs::api_faults` | The faulty names entry's measured image owner, instead of assuming base from its NID. |
| `tiny.rs::image_reads` | Explicit synthetic alternate image for export and internal fixture identities. |
| `atlas-cli/src/mcp.rs` function reader and `mcp/submit.rs::submit` | Optional request JSON `image`, never removed by tool dispatch. |
| `ReviewFunctionId` wrappers in review, queue, submitted_function and CLI run | Wrap/clone the existing full function identity, adding platform/firmware; they do not reconstruct a `FunctionId`. |

The audit also searched assignments to `.image` / `.function`, `fn_` formatting, address/NID
resolvers, choice keys and annotation ownership. Production `fn_` strings in labels, menus and
internal annotation targets are either display text or address keys kept beside a resolved
`Shown`/request image. `reading::subject` uses the selected measurement only to obtain a source
subject address; its resolver result is never used as a new command identity. Serialized API
identities retain their optional image through deserialization.

## Regression checks and controls

- `alternate_public_layout_edits_submit_through_api_and_mcp_with_dropped_image_controls`:
  structure and field edits succeed through API and MCP; identical submissions without identity
  images refuse. MCP also saves through the ordinary Save path.
- `alternate_bind_structure_submits_through_api_and_mcp_with_dropped_image_controls`:
  a measured shared-object candidate binds on the alternate export and persists in names/;
  the dropped-image batch refuses through both transports.
- `every_edit_variant_keeps_the_alternate_submission_context_with_dropped_image_controls`:
  every `Edit::FAMILIES` member reaches submission, with explicit success or semantic/policy
  refusal expectations; every dropped-image submission refuses. Removing a catalog entry fails
  coverage. New variants also require a branch in the exhaustive ownership match.
- `standalone_layout_commands_and_source_forms_use_measured_image_with_base_source_controls`:
  the public layout's owner reply, structure/field source forms and standalone command select
  the measured alternate; base-image evidence refuses and own-image evidence passes.
- `save_faults_retain_the_entries_measured_image_with_base_and_dropped_image_controls`:
  the same missing-return Save check reports alternate and base entry identities separately;
  the alternate name edit without its image refuses.
- `editing_image_isolates_layout_caches_and_restores_them_on_refusal`: alternate layouts and
  proposals differ from warmed base answers; the same base cache objects are restored afterwards.
- `structure_users_keep_the_selected_image_with_base_control`: structure-user identities retain
  the explicit image; the otherwise identical base context returns base users.
- `legacy_model_context_requires_one_platform_with_mixed_documents_control`: readable `Image:`
  survives both legacy context fallbacks; removing it retains base compatibility, and mixed
  platforms remain ambiguous.

The existing image-writing tests continue to cover annotation edits, source checks, Save, check,
model batch acceptance, review and MCP with their planted/dropped-image controls. Base recording
parity is checked by the existing API recording tests. No recording is edited by hand.
