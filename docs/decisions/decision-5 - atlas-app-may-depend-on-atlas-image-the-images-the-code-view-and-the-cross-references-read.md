---
id: decision-5
title: >-
  atlas-app may depend on atlas-image: the images the code view and the
  cross-references read
date: '2026-09-30 18:20'
status: accepted
---
## Context

ps4-abi's abi-session moves into atlas-app (ATL-5.10). Its code view holds each library's image open
from the store (`module_cache::open`, an `atlas_image::image::Image`), turns it into decomp's XML
(`ghidra_image::binary_image`, `imported_libraries`, `address_of`, `destination`) and names its
symbols (`atlas_image::image::Naming`, which the listing's `Naming` wraps); its cross-references
index each image's call sites (`atlas_image::callsites`); and the errno recogniser the listing is
handed runs over the image's module (`Image::module`). The fences allowed atlas-image only to
atlas-decomp and atlas-measure, although architecture.md's rule 3 makes atlas-app the one crate
that joins the domain.

## Decision

- atlas-app may depend on atlas-image: `FENCES` in xtask/src/deps.rs and deny.toml's `[bans] deny`
  gain it as a wrapper of atlas-image, in the same commit, and a test holds that atlas-app holds
  every domain crate but atlas-probe while a front end or atlas-cli on atlas-image is refused.
- atlas-app still never holds atlas-probe: what it needs of an image's module it reaches through
  atlas-image and atlas-measure.

## Alternatives

- Re-export what the session needs of atlas-image from atlas-decomp (its `listing` already
  re-exports `Jump`): no new edge, but atlas-decomp would carry the store's image, the call sites
  and the XML for a caller it does not otherwise serve, and two paths would name one type.
- Move the module cache and the cross-references into atlas-decomp: no new edge, but the store and
  the caller corpora are no reading aid's, and atlas-decomp would then read the project's store.

## Consequences

- One more edge, from the crate that joins the domain to a leaf of it: no cycle is possible.
- Reversed if the session stops opening images itself (a domain crate hands it listings and C
  by identity), and then the edge goes.
