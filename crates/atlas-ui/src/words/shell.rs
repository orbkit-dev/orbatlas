//! The words of the shell's own screens (ATL-55.11): the shortcut sheet, the unsaved edits, the
//! empty and broken states and another firmware (boards `Palette`, `Saving`, `States`,
//! `Firmware`).

/// What opening the project noticed, said in the strip, and its way to Project.
pub const NOTICED: &str = "Opening the project noticed:";
pub const OPEN_PROJECT: &str = "Open Project";

/// The shortcut sheet's keys (board `Palette`), by the command whose key it is.
pub const SHEET_KEYS: [(&str, &str); 8] = [
    (
        "go.open",
        "accept the proposal, or open the menu of the name selected",
    ),
    ("token.name", "name the thing under the cursor"),
    ("view.palette", "find or do anything"),
    ("edit.find", "find in the code"),
    ("edit.undo", "undo the last edit"),
    ("file.save", "save"),
    ("view.queue", "show or hide the list on the left"),
    ("go.back", "back to where you came from"),
];
/// The arrows' row and Esc's (they are no single command's key).
pub const ARROWS: &str = "arrows";
pub const ARROWS_DO: &str = "move through the code, name by name";
pub const ESC: &str = "Esc";
pub const ESC_DO: &str = "close a panel without applying it";
/// The `?` key's row: this sheet.
pub const SHEET_DO: &str = "this sheet";

/// Where the old menu bar's menus went (board `Palette`), with the palette's key and Back's.
pub fn menus(palette: &str, back: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "File",
            "Save is in the top bar. Opening and creating projects is in Project.".into(),
        ),
        (
            "Edit",
            "Undo sits next to every change, and in the unsaved list.".into(),
        ),
        (
            "View",
            format!("The workspaces are the top bar. Everything else: {palette}, Show."),
        ),
        ("Go", format!("{palette}, Go to. {back} goes back.")),
        ("Token", "Right click it in the code, or F2.".into()),
        ("Store, Library", "Both are in Project.".into()),
    ]
}

/// The unsaved edits (board `Saving`).
pub const UNSAVED_NOTE: &str = "Undo takes edits back one at a time, the last first.";
pub const DISCARD_BODY: &str = "The files on disk stay as they are. These edits are gone for good:";
pub const KEEP_THEM: &str = "Keep them";
pub const DISCARD_NOTE: &str =
    "Enter and Esc both keep the edits. Discarding takes a click on its own button.";
pub const NOT_SAVED: &str = "Not saved";
pub const NOT_SAVED_AFTER: &str = "Your edits are still here, unsaved, waiting for you.";
pub const NOT_SAVED_NOTE: &str =
    "This shows where Save was pressed, not in a status bar. Nothing was written.";
pub const STAY: &str = "Keep editing";

/// A save that wrote what passed and refused a file (ATL-62, board `Saving`).
pub const GO_TO_IT: &str = "Go to it";
pub const UNDO_THAT_EDIT: &str = "Undo that edit";
pub const UNDO_THE_LAST: &str = "Undo the last edit";
pub const WRITE_MINE: &str = "Write mine over it";
pub const SAVED_PARTLY_AFTER: &str = "The edit is still here, unsaved, waiting for you.";
pub const SAVED_PARTLY_NOTE: &str = "This shows where Save was pressed, not in a status bar. A \
                                     file that is refused never holds the others back.";

/// `2 of 3 edits saved`.
pub fn saved_of(saved: usize, edits: usize) -> String {
    let what = if edits == 1 { "edit" } else { "edits" };
    format!("{saved} of {edits} {what} saved")
}

/// A file of a library as a person names it: `names/libSceTiny.yaml`, or the image's names for
/// reading.
pub fn file_named(library: &str, file: &str) -> String {
    match file {
        "names" => format!("names/{library}.yaml"),
        _ => format!("{library}'s names for reading"),
    }
}

/// Why a file was not written, in plain words: its first contradiction, a change on disk, or the
/// save's own words.
pub fn not_written(r: &atlas_api::FileRefused) -> String {
    // ATL-73: another platform's file, a take sent there, by its own path.
    let file = match (&r.platform, r.file.as_str()) {
        (Some(p), "names") => format!("names/{p}/{}.yaml", r.library),
        _ => file_named(&r.library, &r.file),
    };
    if r.changed_on_disk {
        return format!(
            "{file} changed on disk since it was read: what is there now is another version than \
             the one your edits were made on, so it was not written over."
        );
    }
    let why = match r.faults.first() {
        Some(f) => super::plain(&f.message),
        None => super::plain(r.why.strip_prefix("not saved ").unwrap_or(&r.why)),
    };
    let why = why.trim_end_matches('.');
    format!("{file} was not written: {why}.")
}

/// The fault to say where every fault a refusal is for says only that a part is not given yet
/// (a step not done): the first, the work left, not a contradiction. `None` where there is none,
/// or where one contradicts the measurement: that is said as a contradiction.
pub fn unfinished(faults: &[atlas_api::SaveFault]) -> Option<&atlas_api::SaveFault> {
    if faults.iter().all(|f| f.unfinished) {
        faults.first()
    } else {
        None
    }
}

/// The part a step not done gives, as a sentence names it: `its return type`, `argument 2's
/// type`.
fn part_left(f: &atlas_api::SaveFault) -> String {
    match (f.step.as_deref(), f.position) {
        (Some("returns"), _) => "its return type".into(),
        (Some("param"), Some(p)) => format!("{}'s type", super::argument(p)),
        (Some("param"), None) => "an argument's type".into(),
        (Some("name"), _) => "its name".into(),
        (Some(k), _) => format!("its {} step", k.replace('_', " ")),
        (None, _) => "a step".into(),
    }
}

/// `sceTinyPassesSecond is not finished: its return type is the next step.`, and how many more
/// functions are not finished where `faults` names others.
pub fn not_finished(f: &atlas_api::SaveFault, faults: &[atlas_api::SaveFault]) -> String {
    let name = f
        .name
        .clone()
        .or_else(|| f.function.as_ref().map(|g| g.function.clone()))
        .unwrap_or_else(|| "A function".into());
    let mut said = format!("{name} is not finished: {} is the next step.", part_left(f));
    let mut others: Vec<&atlas_api::FunctionId> = faults
        .iter()
        .filter_map(|g| g.function.as_ref())
        .filter(|g| Some(*g) != f.function.as_ref())
        .collect();
    others.sort();
    others.dedup();
    match others.len() {
        0 => {}
        1 => said.push_str(" 1 more function is not finished either."),
        n => said.push_str(&format!(" {n} more functions are not finished either.")),
    }
    said
}

/// The link that opens the step not done: `Go to its return type`.
pub fn go_to_part(f: &atlas_api::SaveFault) -> String {
    format!("Go to {}", part_left(f))
}

/// What a save says of a file refused only for work not finished (no contradiction): the
/// function, its next step, and that the edits stay, unsaved, until it is done.
pub fn not_written_unfinished(
    r: &atlas_api::FileRefused,
    f: &atlas_api::SaveFault,
    edits: usize,
) -> String {
    let file = match (&r.platform, r.file.as_str()) {
        (Some(p), "names") => format!("names/{p}/{}.yaml", r.library),
        _ => file_named(&r.library, &r.file),
    };
    let kept = if edits == 1 {
        "Your edit is kept, unsaved"
    } else {
        "Your edits are kept, unsaved"
    };
    format!(
        "{} {kept}; {file} is written once the function's steps are done.",
        not_finished(f, &r.faults)
    )
}

/// What the result panel says where its library is not written now only for work not finished:
/// `what` (`libSceTiny.h`, `its manual page`) is written once the function's steps are done.
pub fn written_once_finished(
    f: &atlas_api::SaveFault,
    faults: &[atlas_api::SaveFault],
    what: &str,
) -> String {
    format!(
        "{} {what} is written once the function's steps are done; what you entered is kept.",
        not_finished(f, faults)
    )
}

/// What Undo takes back first where the edit a file was refused for is not the last (Undo is
/// linear, docs/ui/redesign.md 11.6): `Undo takes back "Argument 2 is const char *to" first; that
/// edit is 2 back.`
pub fn undo_first(last: &str, back: usize) -> String {
    format!(
        "Undo takes back the last edit first, \u{201c}{last}\u{201d}; that edit is {} back.",
        back + 1
    )
}

/// `Discard 3 unsaved edits?`
pub fn discard_question(n: usize) -> String {
    if n == 1 {
        "Discard 1 unsaved edit?".into()
    } else {
        format!("Discard {n} unsaved edits?")
    }
}

/// `Discard 3 edits`.
pub fn discard_button(n: usize) -> String {
    if n == 1 {
        "Discard 1 edit".into()
    } else {
        format!("Discard {n} edits")
    }
}

/// `Saving writes 2 files: names/libkernel.yaml and names/libSceTiny.yaml.`
pub fn saving_writes(files: &[String]) -> Option<String> {
    let list = match files {
        [] => return None,
        [one] => return Some(format!("Saving writes 1 file: {one}.")),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    Some(format!("Saving writes {} files: {list}.", files.len()))
}

/// How long ago an edit was made: `just now`, `2 minutes ago`, `an hour ago`.
pub fn ago(seconds: u64) -> String {
    match seconds {
        0..=59 => "just now".into(),
        60..=119 => "a minute ago".into(),
        120..=3599 => format!("{} minutes ago", seconds / 60),
        3600..=7199 => "an hour ago".into(),
        s => format!("{} hours ago", s / 3600),
    }
}

/// What did not load, and the way on (board `States`).
pub const NOT_LOADED: &str = "This did not load:";
pub const NOT_LOADED_NOTE: &str =
    "Nothing changed. Measuring the library again, in Project, reads it afresh.";

/// The empty and broken states (board `States`).
pub const CANNOT_SHOW: &str = "This function cannot be shown";
pub const MEASURE_AGAIN: &str = "Measure the library again";
pub const OWN_MESSAGE: &str = "show the tool's own message";
pub const OWN_MESSAGE_HIDE: &str = "hide the tool's own message";

/// Why a function cannot be shown, by what refused it: its measurements missing, or the project
/// not answering.
pub fn cannot_show(missing: bool) -> &'static str {
    if missing {
        "Its measurements are not in the project's files. The library may have been measured by \
         an older orbatlas, before this function was covered."
    } else {
        "The project did not answer for it. Measuring the library again reads it afresh."
    }
}

/// `Your names are not affected. Other functions of libSceTinyCaller open as usual.`
pub fn names_safe(library: &str) -> String {
    format!("Your names are not affected. Other functions of {library} open as usual.")
}

/// A library none of whose functions has a name yet.
pub fn nothing_named(library: &str) -> String {
    format!("Nothing is named in {library} yet")
}

/// `It is measured: 3 functions, none with a name. The first step for each is its name.`
pub fn nothing_named_body(n: usize) -> String {
    let functions = if n == 1 { "function" } else { "functions" };
    format!(
        "It is measured: {n} {functions}, none with a name. The first step for each is its name."
    )
}

/// `Start with ojRZtAEqu7w`, and why that one.
pub fn start_with(entry: &str) -> String {
    format!("Start with {entry}")
}
pub const START_WITH_WHY: &str = "the one the tool knows most about";

/// The queue with nothing of the person's move (board `States`).
pub fn nothing_waiting(scope: &str) -> String {
    format!("Nothing is waiting on you in {scope}")
}

/// `9 functions of the set still need a measurement before you can do anything with them.`
pub fn still_waiting(n: usize, set: bool) -> String {
    let of = if set { " of the set" } else { "" };
    if n == 1 {
        format!("1 function{of} is left for later: it needs a measurement first, or has not been opened yet.")
    } else {
        format!("{n} functions{of} are left for later: they need a measurement first, or have not been opened yet.")
    }
}
pub const SEE_WHAT_EACH_NEEDS: &str = "See what each one needs";

/// `Work on all of libkernel`.
pub fn work_on_all(library: &str) -> String {
    format!("Work on all of {library}")
}

/// A search that finds nothing (board `States`).
pub const CLOSE_MATCHES: &str = "Close matches";

/// `Search all of libkernel instead`: the scope widened from the set to its library.
pub fn search_all_of(library: &str) -> String {
    format!("Search all of {library} instead")
}

/// No project open (board `States`).
pub const NO_PROJECT: &str = "No project is open";
pub const NO_PROJECT_BODY: &str = "A project holds your names for one firmware. It needs a folder \
                                   of its own and a store with the console's files.";

/// Another firmware (board `Firmware`).
pub const FIRMWARE: &str = "Firmware";
pub const COMPARE_WITH: &str = "Compare with";
pub const OWN_FIRMWARE: &str = "the one your names are for";
pub const OTHER_FIRMWARE: &str = "in the store · opens for reading";
pub const MARKS_DIFFERS: &str = "marks what differs";
pub const PLATFORM_IN_PROJECT: &str = "The SDK level is in Project. It changes rarely.";
/// The platform pick's heading (ATL-66.5).
pub const PLATFORM: &str = "Platform";
pub const SAME_MEANS: &str = "\"The same\" means the measured facts agree: argument count, \
                              return, what it calls. The bytes may still differ.";
pub const STOP_COMPARING: &str = "Stop comparing";
pub const MARKS_IN_QUEUE: &str =
    "In the queue, a compared function carries the same short mark: the same, differs, not in it.";

/// `You are looking at firmware 9.00`.
pub fn looking_at(other: &str) -> String {
    format!("You are looking at firmware {other}")
}

/// What reading another firmware means.
pub fn looking_body(own: &str, other: &str) -> String {
    format!(
        "Your names are for {own}. Where a function is the same they are shown here too. Nothing \
         can be named while you look at {other}."
    )
}

/// `Back to 11.00`.
pub fn back_to(own: &str) -> String {
    format!("Back to {own}")
}

/// `Functions in 9.00`.
pub fn functions_in(other: &str) -> String {
    format!("Functions in {other}")
}

/// How a function compares, in the list of another firmware, and in its ink.
pub fn compared(c: atlas_api::Compared, own: &str, other: &str) -> (String, crate::theme::Ink) {
    use crate::theme::Ink;
    match c {
        atlas_api::Compared::Same => (format!("the same as in {own}"), Ink::Green),
        atlas_api::Compared::Differs => ("its measured facts differ".into(), Ink::Amber),
        atlas_api::Compared::Absent => (format!("not in {other}"), Ink::Red),
        atlas_api::Compared::Only => (format!("only in {other}"), Ink::Blue),
    }
}

/// The queue's short mark of a function compared (board `Firmware`).
pub fn compared_mark(c: atlas_api::Compared, other: &str) -> String {
    match c {
        atlas_api::Compared::Same => "the same".into(),
        atlas_api::Compared::Differs => "differs".into(),
        atlas_api::Compared::Absent => format!("not in {other}"),
        atlas_api::Compared::Only => format!("only in {other}"),
    }
}

/// A measured fact compared, in plain words (`arity floor` is the least argument count).
pub fn fact_words(fact: &str) -> String {
    let at = |rest: &str| {
        rest.trim_end_matches(']')
            .parse::<usize>()
            .map(|n| n + 1)
            .ok()
    };
    // ATL-66.8: a layout's fact, reached through an argument: `arg0 access_extent`.
    if let Some((n, key)) = fact
        .strip_prefix("arg")
        .and_then(|r| r.split_once(' '))
        .and_then(|(n, k)| Some((n.parse::<usize>().ok()? + 1, k)))
    {
        let what = match key {
            "access_extent" => "the bytes reached",
            "write_extent" => "the bytes written",
            "holes" => "the untouched bytes",
            "extents" => "the accesses",
            _ => "what is measured",
        };
        return format!("{what} through argument {n}");
    }
    if let Some(rest) = fact.strip_prefix("classes[") {
        if let Some(n) = at(rest) {
            return format!("argument {n}'s register class");
        }
    }
    if let Some(rest) = fact.strip_prefix("widths[") {
        if let Some(n) = at(rest) {
            return format!("argument {n}'s width");
        }
    }
    match fact {
        "arity floor" => "the least argument count".into(),
        "arity ceiling" => "the most arguments".into(),
        "float arity floor" => "the least float arguments".into(),
        "float arity ceiling" => "the most float arguments".into(),
        "variadic" => "whether it is variadic".into(),
        "returns" => "what it returns".into(),
        "syscalls" => "the system calls it makes".into(),
        "stub calls" => "the calls it makes".into(),
        "syscall stub" => "the system call its stub makes".into(),
        "sdk gates" => "the SDK versions it checks".into(),
        other => crate::words::plain(other),
    }
}

/// What the result says of the declaration while another firmware is compared.
pub fn fits(other: &str) -> String {
    format!("The same declaration fits {other}.")
}

/// `At 9.00 the code measures otherwise: the least argument count (2, here 1).`
pub fn differs_at(other: &str, facts: &[atlas_api::FactDiffers]) -> String {
    let said: Vec<String> = facts
        .iter()
        .map(|f| {
            let v = |x: &Option<String>| x.clone().unwrap_or_else(|| "nothing".into());
            format!(
                "{} ({}, here {})",
                fact_words(&f.fact),
                v(&f.there),
                v(&f.here)
            )
        })
        .collect();
    format!(
        "At {other} the code measures otherwise: {}.",
        said.join("; ")
    )
}

/// A function on another platform the project holds, as the step card says it (ATL-66.5): the
/// platform and its firmware, how it stands there, whether that differs, each fact that differs
/// (`the least argument count: 2 there, here 1`), and (ATL-66.7) what its entry there offers to
/// take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideWords {
    pub label: String,
    pub words: String,
    pub differs: bool,
    pub facts: Vec<String>,
    /// ATL-100.7 (decision-31 point 7): its code there against its code here, where both read.
    pub code: Option<String>,
    pub take: Option<TakeWords>,
    /// ATL-73: this platform's entry offered to take there.
    pub send: Option<TakeWords>,
}

/// ATL-66.7: the entry on another platform offered to take, in words: what it holds, the button
/// (none once taken), whether taking it replaces this platform's own, and a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakeWords {
    pub holds: String,
    pub button: Option<String>,
    pub replaces: bool,
    pub note: Option<String>,
    /// ATL-73: the take waits on functions the platform taken to does not declare yet: its
    /// button is shown and cannot be pressed.
    pub waits: bool,
    /// ATL-73: a button opening each function it waits on that this library measures.
    pub opens: Vec<String>,
}

/// ATL-70: the button that takes an entry again whose source changed since it was taken.
pub fn take_again_button() -> &'static str {
    "Take it again"
}

/// The button that takes `platform`'s entry: `Take PS4's entry`.
pub fn take_button(platform: &str) -> String {
    format!("Take {}'s entry", crate::words::platform_words(platform))
}

/// What an entry on another platform holds: `its entry there: the return type, 1 parameter`, and
/// whether it is ready on its own platform (ATL-70: a take of an entry not ready there is marked).
pub fn entry_holds(platform: &str, here: Option<&str>, e: &atlas_api::EntryThere) -> String {
    let ready = if e.ready {
        "; judged ready there".to_string()
    } else {
        format!("; not ready on {}", crate::words::platform_words(platform))
    };
    // Taken already, no take is left to check it: the function's own reading here says what is open.
    let reading = match (e.here, &e.reading) {
        (atlas_api::HereHolds::Taken, atlas_api::TakeReading::NotChecked) => {
            TAKEN_READING.to_string()
        }
        (_, reading) => atlas_api::words::take_reading(
            reading,
            &crate::words::platform_words(platform),
            &this_platform(here),
        ),
    };
    format!(
        "its entry there: {}{ready}. {reading}",
        holds_words(&e.holds)
    )
}

/// The session's platform by its name, where the project said it yet.
fn this_platform(here: Option<&str>) -> String {
    here.map_or_else(|| "this platform".into(), crate::words::platform_words)
}

/// Under an entry taken, whose reading the offer does not check (atl-107.68).
pub const TAKEN_READING: &str = "What it leaves to read is in this function's reading.";

/// What a take carries: `the return type, 1 parameter`.
fn holds_words(h: &atlas_api::EntryHolds) -> String {
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let parts: Vec<String> = [
        h.returns.then(|| "the return type".to_string()),
        count(h.params, "parameter", "parameters"),
        h.arity.then(|| "the argument count chosen".to_string()),
        h.documentation.then(|| "the documentation".to_string()),
        count(h.structures, "structure", "structures"),
    ]
    .into_iter()
    .flatten()
    .collect();
    parts.join(", ")
}

/// The entry offered to take, worded (ATL-66.7).
pub fn take_words(platform: &str, here: Option<&str>, e: &atlas_api::EntryThere) -> TakeWords {
    use atlas_api::HereHolds;
    let p = crate::words::platform_words(platform);
    let (button, note) = match e.here {
        HereHolds::Nothing => (
            Some(take_button(platform)),
            Some(format!(
                "Taken with its portable sources, recorded as taken from {p}; held to this \
                 platform's measurement."
            )),
        ),
        HereHolds::Own => (
            Some(take_button(platform)),
            Some(format!(
                "Replaces this platform's own entry with {p}'s, its note kept."
            )),
        ),
        HereHolds::Taken => (
            None,
            Some(format!("This platform's entry is {p}'s, taken.")),
        ),
        HereHolds::Changed => (
            Some(take_again_button().to_string()),
            Some(format!(
                "{p}'s entry changed since it was taken: taken again, it is written as it is \
                 now, its note kept."
            )),
        ),
    };
    waiting(
        TakeWords {
            holds: entry_holds(platform, here, e),
            button,
            replaces: e.here == HereHolds::Own,
            note,
            waits: false,
            opens: Vec::new(),
        },
        &e.needs,
        "this platform",
        "here first",
    )
}

/// ATL-73 (decision-20): `w` waiting on `needs`, where there are any: its button says what it
/// needs `first` and cannot be pressed, the note names each function and the platform `on`
/// that does not declare it, and each this library measures has a button that opens it.
fn waiting(mut w: TakeWords, needs: &[atlas_api::Needed], on: &str, first: &str) -> TakeWords {
    if needs.is_empty() {
        return w;
    }
    let names: Vec<&str> = needs.iter().map(|n| n.name.as_str()).collect();
    let pages: Vec<&str> = needs.iter().map(|n| n.page.as_str()).collect();
    w.button = w
        .button
        .map(|b| format!("{b} \u{2014} needs {} {first}", names.join(", ")));
    w.waits = true;
    w.note = Some(format!(
        "Not taken yet: its see also names {}, which {on} does not declare yet. Take {} {first}.",
        pages.join(", "),
        names.join(", ")
    ));
    w.opens = needs
        .iter()
        .filter(|n| n.function.is_some())
        .map(|n| open_needed(&n.name))
        .collect();
    w
}

/// ATL-73: the button that opens a function a take waits on.
pub fn open_needed(name: &str) -> String {
    format!("Open {name}")
}

/// A function's side on another platform, worded for a session on `here`.
pub fn other_side(s: &atlas_api::OtherSide, here: Option<&str>) -> SideWords {
    use atlas_api::OtherIs;
    let label = crate::words::held_platform(&s.platform, s.firmware.as_deref());
    let (words, differs) = match s.is {
        OtherIs::Same => ("measured there too, every fact the same".to_string(), false),
        OtherIs::Differs => ("measured there otherwise".to_string(), true),
        OtherIs::NotMeasured => ("exported there too, not measured yet".to_string(), false),
        OtherIs::Absent => ("not exported there".to_string(), false),
    };
    let v = |x: &Option<String>| x.clone().unwrap_or_else(|| "nothing".into());
    let facts = s
        .facts
        .iter()
        .map(|f| {
            format!(
                "{}: {} there, here {}",
                fact_words(&f.fact),
                v(&f.there),
                v(&f.here)
            )
        })
        .collect();
    SideWords {
        label,
        words,
        differs,
        facts,
        code: s.code.as_ref().map(crate::words::code_there),
        take: s.entry.as_ref().map(|e| take_words(&s.platform, here, e)),
        send: s.send.as_ref().map(|e| send_words(&s.platform, here, e)),
    }
}

/// The C compared: `differs from 9.00 in 1 place`, or the same.
pub fn code_differs(other: &str, places: usize) -> String {
    match places {
        0 => format!("is the same as in {other}"),
        1 => format!("differs from {other} in 1 place"),
        n => format!("differs from {other} in {n} places"),
    }
}

/// A line one firmware alone has: `11.00 only`.
pub fn only(firmware: &str) -> String {
    format!("{firmware} only")
}

/// `Show 9.00 side by side`, and back.
pub fn side_by_side(other: &str, shown: bool) -> String {
    if shown {
        format!("Hide {other}")
    } else {
        format!("Show {other} side by side")
    }
}

/// The context line's part while another firmware is read or compared.
pub fn for_reading(other: &str) -> String {
    format!("{other}, for reading")
}

/// Under a step card's button when nothing would change: the field is empty, or shows what the
/// entry holds and the form was not taken up.
pub const TYPE_IT_FIRST: &str = "type it first";
pub const HOLDS_IT: &str = "it holds this: change it, or say how you know it, to set it again";
/// The proposal picked is what the entry holds already, with its sources: taken again it would
/// change nothing.
pub const HOLDS_PICK: &str = "it holds this already, with its sources";

/// A step card's kicker: `Next step 3 of 8` where it is the next step, else `Step 2 of 7`, and
/// `Step 2 of 7 · done` where nothing of it is open (a step jumped to).
pub fn step_kicker(i: usize, n: usize, next: bool, done: bool) -> String {
    match (next, done) {
        (true, _) => format!("Next step {} of {n}", i + 1),
        (false, true) => format!("Step {} of {n} · done", i + 1),
        (false, false) => format!("Step {} of {n}", i + 1),
    }
}

/// A name typed for a function known only by its NID (board `Unnamed`).
pub const NOT_THIS_ONE: &str = "Not this one: it hashes to a different code.";
pub const KEEP_TYPING: &str = "Keep typing. The check runs on every letter.";
pub const NEEDS_A_MATCH: &str = "needs a name that matches";
pub const HASH_IS_PROOF: &str =
    "It hashes to the code. A matching name needs no other source: the \
                                 hash is the proof.";

/// ATL-73: the button that takes this platform's entry into `platform`'s names: `Same on PS5:
/// take it there`.
pub fn send_button(platform: &str) -> String {
    format!(
        "Same on {}: take it there",
        crate::words::platform_words(platform)
    )
}

/// ATL-73: this platform's entry offered to take there, worded: what it holds, whether it is
/// ready there too, the button, a note.
pub fn send_words(platform: &str, here: Option<&str>, e: &atlas_api::EntrySend) -> TakeWords {
    let p = crate::words::platform_words(platform);
    let ready = if e.ready {
        ", ready there too: every fact is the same and it is ready here"
    } else {
        ""
    };
    let note = match e.there {
        atlas_api::HereHolds::Changed => format!(
            "Taken to {p} before and changed here since: taken again, {p}'s copy is this entry \
             as it is now{ready}."
        ),
        _ => format!(
            "Written into {p}'s names without switching, its portable sources kept, recorded as taken \
             from this platform{ready}."
        ),
    };
    waiting(
        TakeWords {
            holds: format!(
                "this entry: {}. {}",
                holds_words(&e.holds),
                atlas_api::words::take_reading(&e.reading, &this_platform(here), &p)
            ),
            button: Some(send_button(platform)),
            replaces: false,
            note: Some(note),
            waits: false,
            opens: Vec::new(),
        },
        &e.needs,
        &p,
        "there first",
    )
}

/// The floating panel's head (owner, 2026-10-15): what the panel in it is. The panel's own title
/// says what it edits.
pub const FLOATING_EDIT: &str = "Edit";
pub const FLOATING_SOURCE: &str = "Source";
pub const FLOATING_FAMILY: &str = "Family";
pub const FLOATING_TYPE: &str = "Type";

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::TakeReading;

    /// The offer and confirmation use the shared reading text. The control removes the
    /// open item: portable evidence leaves no reading warning in either direction.
    #[test]
    fn cross_platform_offers_say_which_parts_need_a_reading_here() {
        // The session is on PS4.
        let take_words = |p: &str, e: &atlas_api::EntryThere| super::take_words(p, Some("ps4"), e);
        let send_words = |p: &str, e: &atlas_api::EntrySend| super::send_words(p, Some("ps4"), e);
        let item = atlas_api::ReadingItem {
            key: "taken:function:returns".into(),
            label: atlas_api::words::taken_part("Function", "returns"),
            needs: vec![atlas_api::ReadingNeed::ImageReading],
            left_open: None,
            stale: None,
        };
        let mut entry = atlas_api::EntryThere {
            holds: atlas_api::EntryHolds {
                returns: true,
                ..Default::default()
            },
            ready: true,
            here: atlas_api::HereHolds::Nothing,
            needs: vec![],
            reading: TakeReading::Checked { open: vec![item] },
        };
        let said = atlas_api::words::take_reading(&entry.reading, "PS5", "PS4");
        assert!(take_words("ps5", &entry).holds.contains(&said));
        let mut send = atlas_api::EntrySend {
            holds: entry.holds.clone(),
            ready: false,
            there: entry.here,
            needs: vec![],
            reading: entry.reading.clone(),
        };
        assert!(send_words("ps5", &send).holds.contains(&said));
        entry.reading = TakeReading::Checked { open: vec![] };
        send.reading = entry.reading.clone();
        assert!(!take_words("ps5", &entry).holds.contains("Left open"));
        assert!(!send_words("ps5", &send).holds.contains("Left open"));
        // atl-107.68: not checked yet says so in both directions; checked, above and here, never.
        // Each names whose entry is to be marked ready and where the reading is.
        let not_yet = "has not been checked yet";
        assert!(!take_words("ps5", &entry).holds.contains(not_yet));
        assert!(!send_words("ps5", &send).holds.contains(not_yet));
        entry.reading = TakeReading::NotChecked;
        send.reading = TakeReading::NotChecked;
        for (holds, of, on) in [
            (take_words("ps5", &entry).holds, "PS5", "PS4"),
            (send_words("ps5", &send).holds, "PS4", "PS5"),
            // A project that has not said its platform yet.
            (
                super::take_words("ps5", None, &entry).holds,
                "PS5",
                "this platform",
            ),
            (
                super::send_words("ps5", None, &send).holds,
                "this platform",
                "PS5",
            ),
        ] {
            assert!(holds.contains(not_yet), "{holds}");
            assert!(
                holds.ends_with(&atlas_api::words::take_not_checked(of, on)),
                "{holds}"
            );
        }
        // Taken already, no take is left to check it: the function's own reading says what is open.
        entry.here = atlas_api::HereHolds::Taken;
        let taken = take_words("ps5", &entry).holds;
        assert!(taken.contains(TAKEN_READING) && !taken.contains(not_yet));
        // Its C not read there, neither card says nothing is left; read, above, neither says this.
        entry.reading = TakeReading::Unread { open: vec![] };
        send.reading = entry.reading.clone();
        let unread = atlas_api::words::take_unread;
        assert!(take_words("ps5", &entry).holds.ends_with(&unread("PS4")));
        assert!(send_words("ps5", &send).holds.ends_with(&unread("PS5")));
    }

    #[test]
    fn the_unsaved_words_count_and_list() {
        assert_eq!(discard_question(3), "Discard 3 unsaved edits?");
        assert_eq!(discard_button(1), "Discard 1 edit");
        assert_eq!(
            saving_writes(&[
                "names/libkernel.yaml".into(),
                "names/libSceTiny.yaml".into()
            ])
            .as_deref(),
            Some("Saving writes 2 files: names/libkernel.yaml and names/libSceTiny.yaml.")
        );
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(150), "2 minutes ago");
        // Control: nothing to write says nothing.
        assert_eq!(saving_writes(&[]), None);
    }

    /// ATL-73: a file refused of another platform is named by its own path. The control: the
    /// session's own file.
    #[test]
    fn a_refused_file_of_another_platform_is_named_by_its_path() {
        let mut r = atlas_api::FileRefused {
            library: "libkernel".into(),
            file: "names".into(),
            platform: Some("ps5".into()),
            path: "names/ps5/libkernel.yaml".into(),
            why: "not saved".into(),
            changed_on_disk: false,
            faults: Vec::new(),
            edit: None,
        };
        assert!(not_written(&r).starts_with("names/ps5/libkernel.yaml was not written"));
        r.platform = None;
        assert!(not_written(&r).starts_with("names/libkernel.yaml was not written"));
    }
}
