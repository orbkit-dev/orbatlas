---
id: decision-13
title: >-
  The components live in the GitHub organisation orbkit-dev, under the domain
  orbkit.dev
date: '2026-10-01 08:32'
status: accepted
---
## Context

ps4-abi decision-42 placed orbatlas, orbdata, orbabi and orbdata-private in a GitHub organisation
called orbsdk. On 2026-10-01 the owner bought the domain orbkit.dev, created the GitHub
organisation orbkit-dev, and named it the final home of every component.

## Decision

orbatlas, orbdata, orbabi, orbdata-private and, once it moves, orbsdk are repositories of the
GitHub organisation **orbkit-dev**. The site orbabi publishes, and any other public page, lives
under **orbkit.dev**. The repository names and the split between them stay as decision-42 set
them. The owner creates the remotes.

## Alternatives

- The orbsdk organisation of decision-42, which the owner had also created.

## Consequences

- Nothing published names the orbsdk organisation yet, so no URL changes.
- The local checkouts may stay under `~/src/orbsdk/` until the owner moves them; a path is not an
  address.
- Reversed only by the owner choosing another home.
