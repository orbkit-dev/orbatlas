---
id: decision-1
title: >-
  The front end is egui: atlas-ui over atlas-api, tested with egui_kittest over
  atlas-fake
date: '2026-09-30 10:22'
status: accepted
---
## Context

ps4-abi's workbench was a browser front end: vanilla JavaScript built by hand against an HTTP API
(serve). Its bugs of 2026-09-29/30 had one cause, state kept apart from the data it showed: a C
read before an edit, then addressed by line and token, named another local; a label holding a
checkbox and a field; menus and dialogs that did not close on Esc or a click outside; a space sent
as `+`. Nothing tested them in a browser. The owner wants a native application, as simple as
possible, whose front end runs and is tested without a backend (docs/architecture.md). The spike
ATL-1 built the risky parts in egui: a code view of coloured, clickable, hoverable tokens, a call
card, a token menu, a modal dialog, prose with links in wrapped paragraphs, docked panels. Its
notes hold what was easy and what hurt.

## Decision

- The front end is **egui** (eframe, egui_dock, egui_commonmark, egui_extras), in atlas-ui, drawn
  from a `Theme` of tokens and a small set of components.
- atlas-ui talks to **atlas-api** only. It is tested with **egui_kittest** over **atlas-fake**, by
  accessibility labels and real pointer events, with snapshots. atlas-fake is a dev-dependency of
  atlas-ui, the one exception `xtask check-deps` allows.
- Rust is **1.95** (rust-toolchain.toml), the version egui 0.36 needs.
- **JetBrains Mono NL** (OFL, without ligatures, since egui turns every OpenType feature on) is
  committed under crates/atlas-ui/assets/fonts with its licence and sha256.
- The spike's code is the starting point on main; ATL-1's notes are its record.

## Alternatives

- React + TypeScript in Electron: a pinned Chromium that Playwright tests as it runs, and the canvas
  designs almost translate. But it adds Node and a second language, and an API boundary that must
  be kept in step.
- Flutter: its own renderer, integration tests on macOS. But it adds a third language (Dart), and
  text, links and history must be built by hand.
- Tauri: the system's web view, which cannot be pinned, and on macOS no end-to-end test of the
  application.

## Consequences

- One language and one build (Cargo) for the whole tool. No transport between the front end and
  the application in the desktop app; atlas-api is a Rust trait.
- Components that HTML and CSS give for free are written by hand: about 35 to 360 lines each in the
  spike.
- Reversed if a view needs what egui cannot draw well (large flowing documents, rich tables) often
  enough; atlas-api stays the boundary, so another front end can be put on it.
