// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The words of a person's note on a function (atlas-api's `Edit::Note`): at the foot of the steps,
//! in the palette's list of the functions with one, and on the queue's mark.

/// The heading over the note, at the foot of the steps.
pub const HEADING: &str = "Your note";
/// What the box the note is typed into is found by.
pub const FIELD: &str = "Your note on this function";
/// Where there is none.
pub const NONE: &str = "No note. Write what to come back to, and why.";
pub const WRITE: &str = "Write a note";
pub const EDIT: &str = "Edit the note";
pub const KEEP: &str = "Keep the note";
pub const CANCEL: &str = "Cancel";
/// Under the box: what a note is.
pub const UNDER: &str = "Yours alone, saved in names/ with the rest: no header, manual page or \
                         site carries it, and it changes nothing of the steps. Empty takes it \
                         away.";
/// The palette's list.
pub const LIST: &str = "Functions with a note";
pub const NO_NOTES: &str = "No function has a note yet: write one under a function's step.";
pub const READY: &str = "ready";
pub const NOT_READY: &str = "not ready";
/// What the palette's footer says while it lists them.
pub const FOOTER: &str = "Enter opens the function · type to narrow by name or note · Esc to close";

/// A row's line under its title: its library, and the note's first line.
pub fn under(library: &str, first_line: &str) -> String {
    format!("{library} · {first_line}")
}
