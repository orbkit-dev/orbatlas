---
id: decision-16
title: >-
  The front end's columns are fixed, egui_dock leaves the workspace, and a fence
  allows only an edge the graph has
date: '2026-10-09 08:25'
status: accepted
---
## Context

decision-1 made the front end egui with egui_dock among its crates: every view a dockable tab, the
arrangement saved per viewer, a default layout (ATL-32) and View > Reset the layout. The redesign
the owner approved on 2026-10-08 (docs/ui/redesign.md 4, 5.5, 9 #15 and 11) gives every working
screen the same fixed columns under one top bar: the queue (folded to a rail while an item is worked
on), the material, the result and the evidence of the current step, with the panels that edit in
place of the evidence. ATL-55.1 checked it against the code: nothing needs docking once the layout is
fixed (#15). The dock was also a source of state: a layout saved by an older build, tabs closed and
opened again, a view drawn in a tab of unbounded width.

cargo-deny warns of five allowances of the fences that no edge of the graph uses: atlas-project on
atlas-testkit, egui-wgpu on egui, orbatlas and egui_kittest on eframe, and eframe on egui-wgpu
(features of eframe and egui_kittest the workspace does not turn on, and a dev-dependency
atlas-project never took).

## Decision

This amends decision-1: its front end is egui (eframe, egui_commonmark, egui_extras), without
egui_dock.

- atlas-ui's shell (`blocks::Shell`, ATL-55.5) lays out fixed columns per workspace (Functions,
  Structures, Constants, Module state, Project, Header, Review). Nothing of the layout is saved: no
  layout key in eframe's storage, no default layout, no Reset the layout. What the viewer keeps is the
  recent projects, where each project was left and the steps skipped.
- egui_dock leaves the workspace: Cargo.toml's `[workspace.dependencies]`, atlas-ui's dependencies,
  FENCES in xtask/src/deps.rs and deny.toml's `[bans] deny` (its own fence and its place among egui's
  wrappers), in one commit.
- A fence allows only an edge the graph has. The five allowances cargo-deny reports unmatched are
  removed from FENCES and deny.toml together, which stay equal: atlas-testkit's wrappers lose
  atlas-project, egui's lose egui-wgpu, eframe's lose orbatlas and egui_kittest, egui-wgpu's lose
  eframe. An edge that needs one back (eframe built on wgpu, orbatlas holding eframe itself, a test
  of atlas-project on atlas-testkit) comes with a decision, as any other.

## Alternatives

- Keep egui_dock and lock the layout: the dock's state and its saved layouts stay for nothing it
  still does.
- Keep the unmatched allowances as harmless: each is a permission no check exercises, so a new edge
  through one would pass unseen.

## Consequences

- The guide's screenshots are drawn in the shell (`cargo xtask screenshots`); docs/architecture.md
  and the guide say columns and workspaces, not tabs and a layout.
- A layout saved by an older build is ignored: eframe's storage keeps the text under its old key,
  which nothing reads.
- `cargo xtask deny` reports no unused wrapper.
- Reversed if a view needs to be arranged by the person after all; atlas-api is untouched, so only
  atlas-ui changes.
