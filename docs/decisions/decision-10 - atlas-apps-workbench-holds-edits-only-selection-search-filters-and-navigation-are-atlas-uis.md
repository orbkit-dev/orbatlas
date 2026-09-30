---
id: decision-10
title: >-
  atlas-app's workbench holds edits only; selection, search, filters and
  navigation are atlas-ui's
date: '2026-09-30 21:25'
status: accepted
---
## Context

ps4-abi's workbench carried the TUI's and serve's navigation state: selection, search, set filter, jump history, compare toggles, and methods that return sentences. In orbatlas the front end is atlas-ui (decision-1), talking to atlas-api only.

## Decision

atlas-app's workbench keeps the edits and the answers atlas-api needs; selection, search, filters, history and navigation are atlas-ui's state. Methods reached only by tests are deleted, or exposed through atlas-api where they are features atlas-api lacks (accepting a proposal or a flow, binding a structure, adding a field, marking opaque).

## Alternatives

- Keep the navigation in atlas-app: one more place holding UI state, as ps4-abi had.

## Consequences

- ATL-6 widens to do it.
- Reversed if a second front end (atlas-cli's interactive mode) needs the same navigation; then it goes to a shared crate above atlas-api, not back into atlas-app.
