//! What a person chose: names/ and annotations/, their model, and the checker that holds them to the
//! measurement (ps4-abi decision-1, -18, -38, -39, -40, -41).
//!
//! - [`names`]: `names/<lib>.yaml` read and written, and every refusal of it against measured/;
//!   [`entries`]: its entries typed, unknown keys kept.
//! - [`scopes`]: an entry's `when` and `from`, and the check over every version (ps4-abi decision-29).
//! - [`constant_sets`]: the sets and their bindings (ps4-abi decision-41).
//!   [`family_rows`]: the rows of a family's values as typed, each refused at its field (ATL-85).
//! - [`carry`], [`see_also`]: what a manual page a function takes is held to (ps4-abi decision-40, -33).
//! - [`described`]: what each type is, as decomp is told it and the site shows it (ATL-23, ATL-35).
//! - [`layout`]: a FreeBSD structure held to a measured layout (ps4-abi decision-20, -21).
//! - [`annotations`]: `annotations/<platform>/<fw>/<lib>.yaml`, keyed to one image (ps4-abi decision-38).
//! - [`sets`]: `sets/<name>.list`, a person's list of functions to work on first, resolved against
//!   what is measured and ps4libdoc's tables (decision-9).
//! - [`measured`]: measured/ as the checker reads it, through atlas-format's typed models
//!   (decision-8; the comparison is atlas_format::facts);
//!   [`headers`], [`libc`]: the pinned FreeBSD trees as it looks things up in them.
//! - [`published`]: what no generated file may publish, one rule for the files atlas-generate writes
//!   and for each text of names/ (atl-107.97).
//! - [`reach`]: what the code was read doing through an argument, beside what a run saw
//!   (atl-107.87).
//! - [`cil`], [`error_codes`]: Sony's error codes by their names, read from the CIL assemblies of
//!   a firmware's directory of the person's store at run time (ATL-90): the C shows them, names/
//!   sources a code's name by them and check holds that name to them (decision-25).
//! - [`name_strings`]: a name for an unnamed export found among its image's strings, by its NID
//!   (ATL-59.5).
//!
//! ⚠ Every input is passed by the caller: the FreeBSD trees and the clang through
//! [`headers::PinnedHeaders`], the pages through atlas-external's `Docs`. Nothing here reads
//! pins.toml or knows where a file is.
#![forbid(unsafe_code)]

pub mod annotations;
pub mod begins;
pub mod carry;
pub mod cil;
pub mod constant_sets;
pub mod described;
pub mod entries;
pub mod error_codes;
pub mod family_rows;
pub mod headers;
pub mod layout;
pub mod libc;
pub mod measured;
pub mod name_strings;
pub mod names;
pub mod published;
pub mod reach;
pub mod run_numbers;
pub mod scopes;
pub mod see_also;
pub mod sets;
pub mod sony_constants;
pub mod stepped;
pub mod structure_id;
