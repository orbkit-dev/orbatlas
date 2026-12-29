//! The words of the code's cross-references (ATL-59.10–59.12, boards `Menus`, `CodePanel`): what
//! atlas-api answers of a global's accesses, of a function's direct callers and of a library's C
//! searched, as facts, said as the boards say them.

use atlas_api::{DirectCalls, LibraryFound, Touch, TouchKind, Toucher, Touches};

// ---- whether a call site calls a function directly (board `Menus`, the facts line).

/// What the facts line says of a function no call site of its library calls directly.
pub const NO_DIRECT_CALL: &str = "No call site in this library calls it directly";

/// The fact of a function's direct callers, where there is one to say: none for one that is
/// called, or where the code could not say.
pub fn direct_calls(d: Option<&DirectCalls>) -> Option<&'static str> {
    match d? {
        DirectCalls::NotCalled { .. } => Some(NO_DIRECT_CALL),
        DirectCalls::Called { .. } => None,
    }
}

// ---- every function that touches a global (board `Menus`).

/// The panel's line under its title: what it lists.
pub fn touching(name: &str) -> String {
    format!("every function that touches {name}")
}

/// What one access does, as a verb: "reads it", "writes it", … An access measured/ classifies
/// no way the API names is said so, never read as one of them.
pub fn touch_kind(k: &TouchKind) -> String {
    match k {
        TouchKind::Read => "reads it".into(),
        TouchKind::Write => "writes it".into(),
        TouchKind::ReadWrite => "reads and writes it".into(),
        TouchKind::Address => "takes its address".into(),
        TouchKind::Unclassified { measured } if measured.is_empty() => {
            "touches it in a way the scan does not classify".into()
        }
        TouchKind::Unclassified { measured } => {
            format!("touches it in a way the scan does not classify (it says {measured:?})")
        }
    }
}

/// One access: what it does, how many bytes, and where: "reads it, 8 bytes, at 0xcc7".
pub fn touch(t: &Touch) -> String {
    let what = touch_kind(&t.kind);
    match t.width {
        Some(1) => format!("{what}, 1 byte, at {:#x}", t.at),
        Some(w) => format!("{what}, {w} bytes, at {:#x}", t.at),
        None => format!("{what} at {:#x}", t.at),
    }
}

/// A function's accesses in one sentence: "sceTinyDeviceSize reads it, 8 bytes, at 0xcc7; …".
pub fn toucher(f: &Toucher) -> String {
    let all: Vec<String> = f.touches.iter().map(touch).collect();
    format!("{} {}.", f.name, all.join("; "))
}

/// Where a function's first access is seen, a jump to it: "sceTinyDeviceSize · 0xcc7".
pub fn toucher_place(f: &Toucher) -> String {
    match f.touches.first() {
        Some(t) => format!("{} · {:#x}", f.name, t.at),
        None => f.name.clone(),
    }
}

/// What the panel says under the functions: what the accesses were read from and what that
/// reading cannot see; and the functions the scan could not read whole.
pub fn touches_note(t: &Touches) -> String {
    let mut words = format!(
        "Read from the code of {}: the scan sees the addresses its instructions name. An address \
         the code computes is not seen, so a function not listed may still touch it.",
        t.image
    );
    if !t.undecoded.is_empty() {
        let names: Vec<&str> = t.undecoded.iter().map(|f| f.function.as_str()).collect();
        words.push_str(&format!(
            " The scan could not read all of {}: what they do here is not known.",
            names.join(", ")
        ));
    }
    if t.undecoded_unknown {
        words.push_str(
            " The scan found no access to this module's data, and did not keep which functions it \
             could not read, if any.",
        );
    }
    words
}

/// What the panel says where no function's access is measured.
pub const NO_TOUCH: &str = "no function's access to it is measured";

// ---- Find over the whole library (board `CodePanel`).

pub const THIS_FUNCTION: &str = "this function";
pub const WHOLE_LIBRARY: &str = "whole library";

/// The row of a search running: what it does.
pub fn finding(text: &str, library: &str) -> String {
    format!(
        "Finding \u{201c}{}\u{201d} in the C of {library}",
        text.trim()
    )
}

/// How far it is.
pub fn finding_progress(done: u32, total: Option<u32>) -> String {
    match total {
        Some(n) => format!("{done} of {n} functions read"),
        None => format!("{done} functions read"),
    }
}

/// What a search found, in one line.
pub fn found(f: &LibraryFound) -> String {
    let n = f.count();
    let fns = f.functions.len();
    let mut words = match (n, fns) {
        (0, _) => format!("None found in the C of {} functions.", f.searched),
        (1, _) => format!("1 match, in the C of 1 of {} functions.", f.searched),
        (n, 1) => format!("{n} matches, in the C of 1 of {} functions.", f.searched),
        (n, k) => format!("{n} matches, in the C of {k} of {} functions.", f.searched),
    };
    match f.unread.len() {
        0 => {}
        1 => words.push_str(" 1 function was not searched: its C could not be read here."),
        k => words.push_str(&format!(
            " {k} functions were not searched: their C could not be read here."
        )),
    }
    words
}

/// What Enter does while the whole library is the scope, before a search ran.
pub const FIND_LIBRARY_NOTE: &str =
    "Enter: search the C of every function of the library · Esc: close";

/// A line found, as its row says it: "line 19".
pub fn found_line(line: usize) -> String {
    format!("line {}", line + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind is said as a verb, an unclassified one as unclassified with measured/'s word;
    /// the control: a read is not said as an unclassified access.
    #[test]
    fn an_unclassified_access_is_said_so() {
        assert_eq!("reads it", touch_kind(&TouchKind::Read));
        assert_eq!("takes its address", touch_kind(&TouchKind::Address));
        let odd = touch_kind(&TouchKind::Unclassified {
            measured: "prefetch".into(),
        });
        assert!(
            odd.contains("does not classify") && odd.contains("prefetch"),
            "{odd}"
        );
        assert!(!touch_kind(&TouchKind::Read).contains("classify"));
    }

    /// A scan whose record cannot say what it could not decode says so; the control names none.
    #[test]
    fn a_scan_that_did_not_keep_what_it_could_not_read_says_so() {
        let note = |undecoded_unknown| {
            touches_note(&Touches {
                address: 0x10,
                start: 0x10,
                end: 0x11,
                extent: atlas_api::Extent::Accessed,
                functions: vec![],
                image: "invented.sprx".into(),
                undecoded: vec![],
                undecoded_unknown,
            })
        };
        assert!(note(true).contains("did not keep which functions"));
        assert!(!note(false).contains("could not read"));
    }

    /// Only a function no call site calls has the fact; the controls, one called and one the
    /// code could not say, have none.
    #[test]
    fn only_a_function_not_called_directly_says_so() {
        assert_eq!(
            Some(NO_DIRECT_CALL),
            direct_calls(Some(&DirectCalls::NotCalled { passed: 1 }))
        );
        assert_eq!(None, direct_calls(Some(&DirectCalls::Called { sites: 2 })));
        assert_eq!(None, direct_calls(None));
    }
}
