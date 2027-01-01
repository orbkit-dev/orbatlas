//! The words of Project, Header and Review (ATL-55.10, boards `Project`, `ProjectDialogs`,
//! `Header`, `Review`): what atlas-api answers of a project, a header and a review, as ids and
//! facts, said as the boards say it.

use atlas_api::{DeclarationKind, Found, HeaderDeclaration, Outcome, Remade, ReviewChange, Tally};

// ---- the jobs, in their rows.

/// What a job asked while another runs is told.
pub const ANOTHER_JOB: &str = "Another job is running: let it end, or cancel it, first.";
/// A job cancelled: it changed nothing.
pub const CANCELLED: &str = "Cancelled: nothing changed.";
pub const CANCEL: &str = "Cancel";

// ---- Project (board `Project`).

pub const PICK_UP: &str = "Pick up where you left off";
pub const CONTINUE: &str = "Continue";
pub const SETS: &str = "Sets";
pub const SETS_NOTE: &str =
    "the functions one application needs; a finished set means it links against your headers";
pub const LIBRARIES: &str = "Libraries";
pub const LIBRARIES_NOTE: &str = "each one becomes one header";
pub const SET_HEADS: [&str; 6] = [
    "set",
    "functions",
    "ready",
    "your move",
    "later",
    "libraries",
];
pub const LIBRARY_HEADS: [&str; 6] = [
    "library",
    "functions",
    "ready",
    "your move",
    "later",
    "not yours",
];
pub const WORK_ON_IT: &str = "Work on it";
pub const OPEN: &str = "Open";
pub const MEASURE: &str = "Measure";
pub const SHOW_ALL: &str = "Show all";
pub const NEW_SET: &str = "A new set from an application…";
/// Why a set from an application cannot be made yet: nothing reads an application's imports.
pub const NEW_SET_WHY: &str =
    "Not there yet: orbatlas cannot read which functions a program imports.";
/// The legend under the libraries, its four words with what each means.
pub const LEGEND: [(&str, &str); 4] = [
    ("ready", "signed off by you"),
    ("your move", "only your decision is missing"),
    ("later", "needs a measurement or is not opened yet"),
    (
        "not yours",
        "comes from libc or is for system processes only",
    ),
];

/// The library's line of the card that picks up where the viewer left off: `libkernel · set
/// orbsdk · left: description, see also`.
pub fn pick_up(library: &str, set: Option<&str>, left: Option<&str>) -> String {
    let mut parts = vec![library.to_string()];
    if let Some(s) = set {
        parts.push(format!("set {s}"));
    }
    if let Some(l) = left {
        parts.push(l.to_string());
    }
    parts.join(" · ")
}

/// A tally's five numbers as Project's tables show them: every function, ready, your move,
/// later (in progress and untouched), not yours (libc's and system processes').
pub fn counts(t: &Tally) -> [usize; 5] {
    let n = |ids: &[&str]| -> usize {
        t.groups
            .iter()
            .filter(|(g, _)| ids.contains(&g.as_str()))
            .map(|(_, n)| *n)
            .sum()
    };
    [
        t.groups.iter().map(|(_, n)| *n).sum(),
        n(&["ready"]),
        n(&["exhausted"]),
        n(&["in_progress", "untouched"]),
        n(&["linked", "system"]),
    ]
}

/// The digest card (board `Project`): the measurements come from an older orbatlas.
pub const DIGEST_TITLE: &str = "The measurements come from an older orbatlas";
pub const DIGEST_TEXT: &str =
    "Your names and sources are not affected. A measured fact may be out of date until you regenerate.";
pub const DIGEST_SHOW: &str = "show the two build digests";
pub const DIGEST_HIDE: &str = "hide the two build digests";
pub const REGENERATE: &str = "Regenerate measurements";
pub const REGENERATING: &str = "Regenerating measurements…";
pub const REGENERATING_NOTE: &str =
    "You can keep working. Functions refresh one library at a time.";
pub const REGENERATED: &str = "Measurements are current. Nothing you entered was changed.";

/// The regeneration's failure, in its card.
pub fn regenerate_failed(why: &str) -> String {
    format!("The measurements were not regenerated: {why} Nothing changed.")
}

/// How far a job that counts files is: `3 of 4 files made`.
pub fn files_done(done: u32, total: Option<u32>, verb: &str) -> Option<String> {
    total.map(|n| {
        let files = if n == 1 { "file" } else { "files" };
        format!("{done} of {n} {files} {verb}")
    })
}

/// A library of the store not measured yet, in its row, by where its job stands.
pub const NOT_MEASURED: &str = "In the store, not measured yet. Nothing can be named until it is.";
pub const MEASURING: &str = "Measuring… its functions appear here when it finishes.";
pub const MEASURED: &str = "Measured just now. Ready to open.";

/// A measuring that did not finish, in its row.
pub fn measure_failed(why: &str) -> String {
    format!("Not measured: {why} Nothing changed.")
}

/// The libraries whose numbers are being counted again (ATL-31): they show those from before,
/// dimmed, until they are counted.
pub fn counting(libraries: &[String]) -> String {
    format!("Counting again: {}…", libraries.join(", "))
}

/// How many libraries of the store are left out of the table: `3 more libraries in the store,
/// not measured yet`.
pub fn more_libraries(n: usize) -> String {
    if n == 1 {
        "1 more library in the store, not measured yet".into()
    } else {
        format!("{n} more libraries in the store, not measured yet")
    }
}

pub const RESULT: &str = "Result";
pub const RESULT_NOTE: &str = "what orbsdk gets from this project";
pub const MAN_PAGES: &str = "man pages";
pub const ONE_PER_FUNCTION: &str = "one per function";
pub const WEBSITE: &str = "website";
pub const NO_DECOMPILED_CODE: &str = "no decompiled code";
pub const NOT_READY_TOO: &str =
    "A header also carries functions that are not ready, with whatever is already settled.";
pub const OPEN_A_HEADER: &str = "Open a header";
pub const REVIEW_WHAT_CHANGED: &str = "Review what changed…";
pub const PREVIEW_IN_BROWSER: &str = "Preview in browser";

/// A library's header as the result lists it: `include/orbis/libkernel.h`.
pub fn header_path(library: &str) -> String {
    format!("include/orbis/{library}.h")
}

/// How many functions of a library are ready, as the result lists it.
pub fn ready_count(n: usize) -> String {
    format!("{n} ready")
}

pub const LOOKING: &str = "What you are looking at";
pub const LOOKING_NOTE: &str = "set once here, shown in the top bar";

/// A recent project's line under its name (board `ProjectDialogs`): `<dir> · PS4 11.00`, its
/// directory alone where nothing more was kept of it.
pub fn recent_line(root: &str, platform: &str, firmware: Option<&str>) -> String {
    match (platform.is_empty(), firmware) {
        (false, Some(f)) => format!("{root} · {} {f}", platform_words(platform)),
        (false, None) => format!("{root} · {}", platform_words(platform)),
        (true, _) => root.to_string(),
    }
}

/// The firmware the names are for, fixed when the project was made (docs/ui/redesign.md 11.7).
pub fn firmware_fixed(firmware: &str) -> String {
    format!("{firmware}, the one your names are for")
}

pub const NOTHING: &str = "nothing";
pub const EVERY_SDK: &str = "every";

/// Another firmware compared with, as its pick says it.
pub fn compare_with(firmware: &str) -> String {
    format!("{firmware}: mark what differs")
}

pub const FILES: &str = "Where the files are";
pub const OPEN_ANOTHER: &str = "Open another project…";
pub const ADD_DUMP: &str = "Add a firmware dump…";
pub const ADD_TITLE: &str = "Add a title…";
pub const ANOTHER_STORE: &str = "Point at another store…";
pub const JOBS_IN_ROWS: &str = "A long job such as adding a dump runs in the row it belongs to, with Cancel next to it. It never covers the screen.";
pub const NO_STORE: &str = "no store: point at one";

/// The store as Project names it: `../store · PS4 firmware 11.00 and 9.00`.
pub fn store_line(root: &str, platform: &str, firmwares: &[String]) -> String {
    match firmwares {
        [] => root.to_string(),
        [one] => format!("{root} · {} firmware {one}", platform_words(platform)),
        [rest @ .., last] => format!(
            "{root} · {} firmware {} and {last}",
            platform_words(platform),
            rest.join(", ")
        ),
    }
}

/// A platform's id as it is said: `ps4` is PS4.
pub fn platform_words(platform: &str) -> String {
    platform.to_uppercase()
}

/// A platform the project holds, with the firmware its names are for there: `PS5 7.00`.
pub fn held_platform(platform: &str, firmware: Option<&str>) -> String {
    match firmware {
        Some(f) => format!("{} {f}", platform_words(platform)),
        None => platform_words(platform),
    }
}

/// A platform the project holds that nothing is measured of yet (ATL-66.5, board `States`).
pub fn nothing_measured_on(platform: &str, firmware: Option<&str>) -> String {
    format!(
        "Nothing of {} is measured yet",
        held_platform(platform, firmware)
    )
}

/// What it says under it.
pub const NOTHING_MEASURED_BODY: &str =
    "Its libraries are in the store. A library is named once it is \
     measured: Project lists them, each with Measure.";

/// The session moved to another platform (ATL-66.5).
pub fn on_platform(platform: &str) -> String {
    format!("Now on {}: every view shows it", platform_words(platform))
}

/// A platform of the store offered to join the project (ATL-66.5).
pub fn join_words(platform: &str, firmware: &str) -> String {
    format!(
        "Add {} {firmware} to this project",
        platform_words(platform)
    )
}

/// A platform joined the project.
pub fn joined(platform: &str, firmware: &str) -> String {
    format!(
        "{} {firmware} is in the project: your names for it are for {firmware}",
        platform_words(platform)
    )
}

/// A dump being added, in its row: `Adding PS4 9.00`.
pub fn adding(platform: &str, firmware: &str) -> String {
    format!("Adding {} {firmware}", platform_words(platform))
}

/// A dump added: `PS4 9.00 is in the store. Nothing is measured yet: …`.
pub fn added(platform: &str, firmware: &str) -> String {
    format!(
        "{} {firmware} is in the store. Nothing is measured yet: measure a library when you want to compare it.",
        platform_words(platform)
    )
}

/// A title being added, in its row.
pub fn adding_title(dir: &str) -> String {
    format!("Adding {dir}")
}

/// A title added.
pub fn added_title(said: &str) -> String {
    format!("{said}. Its calls are read the next time a library is measured.")
}

/// A job of the store that did not finish, in its row.
pub fn store_failed(why: &str) -> String {
    format!("Not added: {why} Nothing changed.")
}

// ---- the project's dialogs (board `ProjectDialogs`).

pub const PROJECTS_CAPTION: &str = "Open another project, or start one";
pub const OPEN_A_PROJECT: &str = "Open a project";
pub const RECENT: &str = "Recent";
pub const OR_A_FOLDER: &str = "or a folder";
pub const START_A_NEW_ONE: &str = "Start a new one";
pub const FIRMWARE_FIXED_NOTE: &str =
    "The firmware you pick is the one your names are for. It cannot be changed later, only compared.";
pub const CREATE: &str = "Create the project";
pub const PICK_A_STORE: &str = "Name a store first: its firmwares are offered here.";
pub const STORE_CAPTION: &str = "Point at another store: checked before anything changes";
pub const STORE_TITLE: &str = "Where the console's files are";
pub const FOUND_IN: &str = "Found in that folder";
pub const STORE_NOTE: &str = "The project keeps its old store until a new one passes this check.";
pub const USE_STORE: &str = "Use this store";
pub const DUMP_CAPTION: &str = "Add a firmware dump: it runs in its own row";
pub const DUMP_TITLE: &str = "Add a firmware dump";
/// The box of what a dump says of itself (ATL-59.26).
pub const READ_FROM_DUMP: &str = "Read from the dump";
/// A dump or a store being read, nothing shown of it yet.
pub const READING_IT: &str = "Reading it…";
/// A dump whose firmware is no row of the firmware table: the person says which.
pub const FIRMWARE_NOT_READ: &str =
    "Its firmware is not one the firmware table states: say which it is.";

/// What a dump says of itself, in the box: `PS4 · firmware 9.00 · 4 files · 353520 bytes`.
pub fn dump_read(platform: &str, firmware: Option<&str>, files: u64, bytes: u64) -> String {
    let firmware = firmware.map_or_else(
        || "firmware not read".to_string(),
        |f| format!("firmware {f}"),
    );
    let files = if files == 1 {
        "1 file".to_string()
    } else {
        format!("{files} files")
    };
    format!(
        "{} · {firmware} · {files} · {bytes} bytes",
        platform_words(platform)
    )
}
pub const COPY_INTO_STORE: &str = "Copy it into the store";
pub const DUMP_NOTE: &str =
    "Then, in Project, under \"Where the files are\", its row says how far it is.";
pub const TITLE_CAPTION: &str = "Add a title: the calls it makes are evidence";
pub const TITLE_TITLE: &str = "Add a title";
pub const TITLE_SAY: &str =
    "A title's programs, or Sony's applications with an id: what its programs call is read as evidence.";

/// A firmware the store holds, as the check lists it; the project's own said so.
pub fn found_firmware(platform: &str, firmware: &str, ours: bool) -> String {
    let own = if ours {
        ", the one this project is for"
    } else {
        ""
    };
    format!("{} firmware {firmware}{own}", platform_words(platform))
}

/// A store that lacks the project's firmware, in the check.
pub fn store_unusable(firmware: &str) -> String {
    format!("This store cannot be used: without {firmware} the project cannot open its libraries.")
}

pub const STORE_USABLE: &str = "This store holds the firmware this project is for.";

/// Its offer to add the missing dump: `Add an 11.00 dump to it…`.
pub fn add_dump_to(firmware: &str) -> String {
    format!("Add an {firmware} dump to it…")
}

/// Why a dump cannot be added to the store checked: a dump goes to the project's own store.
pub const ADD_DUMP_TO_WHY: &str = "A dump is added to the project's own store; point at this one first, or add it from its own project.";

/// Keep the store the project has: `Keep ../store`.
pub fn keep_store(root: &str) -> String {
    format!("Keep {root}")
}

// ---- Header (board `Header`).

pub const DOES_IT_BUILD: &str = "Does it build?";
pub const COMPILES_ALONE: &str = "Compiles on its own";
pub const DOES_NOT_COMPILE: &str = "Does not compile on its own";
pub const NOT_COMPILED: &str = "Not compiled";
pub const CHECKS_HOLD_NOTE: &str = "a wrong number would stop the build at the line that names it";

/// The asserts' line: `4 size and offset checks hold`.
pub fn checks_hold(n: usize) -> String {
    match n {
        0 => "It makes no size or offset check".into(),
        1 => "1 size and offset check holds".into(),
        n => format!("{n} size and offset checks hold"),
    }
}

pub const STRUCTURES: &str = "Structures";
pub const FUNCTIONS: &str = "Functions";
pub const RESULT_WHOLE: &str = "Result, the whole file";
pub const COPY_FILE: &str = "Copy the file";
pub const FILE_NOTE: &str = "As the generator would write it right now, unsaved edits included. Click a declaration to see why it reads the way it does.";
pub const COMPLETE: &str = "complete";
pub const PARTIAL: &str = "partial";
pub const HEADER_LEGEND: [(&str, &str); 2] = [
    ("complete", "the line says everything you entered"),
    (
        "partial",
        "the line says less than you entered, and the panel on the right says why",
    ),
];
pub const UNNAMED_NOT_DECLARED: &str = "A function with no name yet is not declared here.";
pub const SHOW_ONLY: &str = "Show only:";
pub const ONLY_PARTIAL: &str = "partial";
pub const ONLY_NOT_READY: &str = "not ready";
pub const SHOW_EVERY: &str = "every";
pub const THIS_DECLARATION: &str = "This declaration";
pub const HEADER_SAYS: &str = "the header says";
pub const YOU_ENTERED: &str = "you entered";
pub const SAYS_LESS: &str = "The header says less than you entered.";
pub const MATCHES: &str = "Matches everything you entered.";
pub const OPEN_IN_STRUCTURES: &str = "Open in Structures";
pub const EVIDENCE_ABOUT: &str = "what each part of the line rests on";
pub const NOTHING_DECLARED: &str = "Nothing in this library is declared yet.";
pub const NO_HEADER: &str = "No header is written for this library now.";

/// What a declaration's row says of it: `complete · not marked ready`, `partial · argument list
/// left out`, `complete · 2 regions are filler`.
pub fn declaration_note(d: &HeaderDeclaration) -> String {
    let state = if d.says_less { PARTIAL } else { COMPLETE };
    let why = match d.kind {
        DeclarationKind::Function if d.says_less => "argument list left out".to_string(),
        DeclarationKind::Function if d.ready => "marked ready".to_string(),
        DeclarationKind::Function => "not marked ready".to_string(),
        DeclarationKind::Structure => match d.filler {
            0 => "every region typed".to_string(),
            1 => "1 region is filler".to_string(),
            n => format!("{n} regions are filler"),
        },
    };
    format!("{state} · {why}")
}

/// A structure as the header says it: `24 bytes, 3 fields`.
pub fn structure_says(d: &HeaderDeclaration) -> String {
    let fields = match d.fields {
        1 => "1 field".to_string(),
        n => format!("{n} fields"),
    };
    match d.size {
        Some(s) => format!("{s} bytes, {fields}"),
        None => fields,
    }
}

/// A structure as entered: `1 field named, 2 regions left as filler`.
pub fn structure_entered(d: &HeaderDeclaration) -> String {
    let named = d.fields.saturating_sub(d.filler);
    let named = match named {
        1 => "1 field named".to_string(),
        n => format!("{n} fields named"),
    };
    match d.filler {
        0 => named,
        1 => format!("{named}, 1 region left as filler"),
        n => format!("{named}, {n} regions left as filler"),
    }
}

/// Why a structure reads as it does: its checks guard it.
pub fn structure_why(asserts: Option<usize>) -> String {
    let guarded = match asserts {
        Some(1) => "One size and offset check guards it in this file.".to_string(),
        Some(n) if n > 1 => format!("{n} size and offset checks guard this file."),
        _ => String::new(),
    };
    format!("{guarded} Naming a filler region later changes one line and moves nothing.")
        .trim()
        .to_string()
}

/// Why a complete function is not ready yet.
pub fn not_ready_yet(next: &str) -> String {
    format!("It is not marked ready yet: {next} is still open.")
}

pub const READY_ALREADY: &str = "It is marked ready, and the header says all of it.";

/// The card's button: `Go to its next step: argument count`.
pub fn go_to_step(step: &str) -> String {
    format!("Go to its next step: {step}")
}

/// The count of declarations a section holds more than it shows.
pub fn more_declarations(n: usize) -> String {
    if n == 1 {
        "and 1 more declaration".into()
    } else {
        format!("and {n} more declarations")
    }
}

/// What a fold of the file says: how many lines, what they are, and that every one is in the file
/// (docs/ui/redesign.md 6: folded text is honest).
pub fn folded(n: usize, what: &str) -> String {
    let lines = if n == 1 { "line" } else { "lines" };
    format!("{n} {what}{lines} folded, all of them in the file")
}

/// A run of `_Static_assert`s folded: `4 _Static_asserts folded, 16 lines, all of them in the file`.
pub fn asserts_folded(count: usize, lines: usize) -> String {
    let what = if count == 1 {
        "1 _Static_assert".to_string()
    } else {
        format!("{count} _Static_asserts")
    };
    format!("{what} folded, {lines} lines, all of them in the file")
}

/// A declaration's C++ spelling folded under its C line (docs/ui/redesign.md 11.1).
pub fn cxx_folded(lines: usize) -> String {
    format!("its C++ spelling folded, {lines} lines, all of them in the file")
}

/// The pragmas that switch a compiler warning off for a section, and back on, folded.
pub fn pragmas_folded(lines: usize) -> String {
    format!(
        "{lines} lines folded: a compiler warning switched off or back on, all of them in the file"
    )
}

// ---- Review (board `Review`).

pub const READ_ONLY_REVIEW: &str = "Reviewing is read only. Merge accepts the batch.";
pub const PULL_REQUEST: &str = "Pull request";
pub const REVIEW_ANOTHER: &str = "Review another…";
pub const REVIEW_ONE: &str = "Review a pull request";
pub const REVIEW_FIELD: &str = "pull request";
pub const REVIEW_START: &str = "Review it";
pub const REVIEW_HINT: &str = "a number, a branch or commit, or a clone's path";
pub const NO_REVIEW: &str = "No pull request is under review.";
pub const NO_REVIEW_NOTE: &str = "Choose a pull request on the left. It is read and checked apart from your working tree. Merge accepts the batch after every function is ok.";
pub const WHAT_IT_CHANGES: &str = "What it changes";
/// A pull request's functions, in Review's queue (board `ReviewFunction`).
pub const REVIEW_FUNCTIONS: &str = "The pull request's functions";
pub const BY_WHAT_IT_DOES: &str = "Changes are listed by what they do to a function, a structure or a constant, not by the lines of the YAML file.";
pub const WHAT_IT_DOES: &str = "What it does to the result";
pub const TAB_HEADER: &str = "Header";
pub const TAB_MANUAL: &str = "Manual page";
pub const TAB_C: &str = "C";
pub const VERDICT: &str = "Verdict";
pub const ACCEPT: &str = "Accept";
pub const NOTHING_TO_REVIEW: &str = "Nothing to review";
pub const NOTHING_TO_COMMIT: &str = "Nothing to commit";
pub const REJECT: &str = "Reject";
/// The verdict's title while a check has not ended, and where the checks were stopped
/// (atl-107.65).
pub const CHECKING: &str = "Checking";
pub const NO_VERDICT: &str = "No verdict";
pub const COPY_SUMMARY: &str = "Copy the summary";
pub const COPY_NOTE: &str = "to paste into the pull request";
pub const CHECKS: &str = "Checks";
pub const WHY_IT_FAILS: &str = "Why it fails";
pub const CHECKER_OWN: &str = "show the checker's own message";
pub const NOTHING_TO_FIX: &str = "Nothing for you to fix";
pub const IN_THE_SUMMARY: &str =
    "All three are in the summary you copy, so the author knows what to change.";
pub const ONE_OF_THREE: &str = "One of three things is true, and each has its own fix:";
pub const THREE_FIXES: [&str; 3] = [
    "The name is misspelled. Correct it.",
    "The function belongs to another library. Move the entry there.",
    "It exists but was never measured. The entry must say so with unmeasured: true.",
];
pub const IN_STEP: &str = "The header, the manual page and the C are each generated from both sides by the same code: only what the pull request changes differs.";

// ---- Review what I changed (ATL-72).

pub const REVIEW_MINE: &str = "Review what I changed";
pub const REVIEW_MINE_AGAIN: &str = "Review what I changed again";
pub const MINE_BADGE: &str = "nothing is sent: only Commit writes";
pub const WHAT_I_CHANGED: &str = "What I changed";
pub const MINE_IN_STEP: &str = "The header, the manual page and the C are each generated from HEAD and from your saved files by the same code: only what you changed differs.";
pub const READY_TO_COMMIT: &str = "Ready to commit";
pub const NOT_READY: &str = "Not ready to commit";
pub const COPY_NOTE_MINE: &str = "a commit message";
pub const BY_LIBRARY: &str = "By library";
pub const COMMIT: &str = "Commit";
pub const COMMIT_WHOLE: &str = "One commit";
pub const COMMIT_PER_LIBRARY: &str = "One per library";
pub const COMMIT_MESSAGE: &str = "commit message";
pub const COMMIT_NOTE: &str = "git commits as you, in your repository: your name and email, your hooks. Nothing is added to the message.";
pub const OUTSIDE_TITLE: &str = "Files outside the data";
pub const OUTSIDE_NOTE: &str = "Nothing is committed while these are changed, and they are left as they are: commit them yourself, or put them back, then review again.";
pub const COMMITTED: &str = "Committed";
pub const COMMITTED_NOTE: &str = "Your files are as they were; HEAD is the last commit above.";
/// A commit running, in its row.
pub const COMMITTING: &str = "Committing…";

/// The unsaved edits the review leaves out: `2 unsaved edits are not in it. Save them, then
/// review again.`
pub fn unsaved_out(n: usize) -> String {
    match n {
        0 => "Nothing is unsaved: the review is everything you saved.".into(),
        1 => "1 unsaved edit is not in it. Save it, then review again.".into(),
        n => format!("{n} unsaved edits are not in it. Save them, then review again."),
    }
}

/// A library's counts in a line: `1 named · 2 retyped · 1 made ready`; what else changed, or how
/// many files, where nothing is counted.
pub fn mine_counts(counts: [usize; 5], other: usize, files: usize) -> String {
    const WHAT: [&str; 5] = [
        "named",
        "retyped",
        "made ready",
        "taken across",
        "annotated",
    ];
    let mut said: Vec<String> = counts
        .iter()
        .zip(WHAT)
        .filter(|(n, _)| **n > 0)
        .map(|(n, w)| format!("{n} {w}"))
        .collect();
    if other > 0 {
        said.push(format!("{other} changed otherwise"));
    }
    if said.is_empty() {
        said.push(if files == 1 {
            "1 file".into()
        } else {
            format!("{files} files")
        });
    }
    said.join(" · ")
}

/// What a library is called in the review: `PS4 · libSceTiny`; `Other files` for the rest.
pub fn mine_library(platform: Option<&str>, library: &str) -> String {
    match platform {
        Some(p) => format!("{} · {library}", p.to_uppercase()),
        None => "Other files".into(),
    }
}

/// The base and the side of the working tree's review: `HEAD b902ebf77ced → your saved files`.
pub fn head_mine(base: &str) -> String {
    format!("HEAD {} → your saved files", &base[..base.len().min(12)])
}

/// The working tree's item in the queue: `ready to commit · every check passes`.
pub fn mine_note(pass: bool, failing: usize) -> String {
    if pass {
        "ready to commit · every check passes".into()
    } else if failing == 1 {
        "not ready · 1 check fails".into()
    } else {
        format!("not ready · {failing} checks fail")
    }
}

/// What the verdict says of the working tree.
pub fn mine_text(pass: bool, files: usize, outside: usize) -> String {
    let changed = if files == 1 {
        "1 file of the data changed".to_string()
    } else {
        format!("{files} files of the data changed")
    };
    match (pass, outside) {
        (true, 0) => {
            format!("{changed}, every check passing. Commit it here, or copy the message.")
        }
        (true, n) => format!(
            "{changed}, every check passing, but {n} file(s) outside the data changed too: \
             nothing is committed while they are."
        ),
        (false, _) => format!("{changed}. A check fails: fix it and save, then review again."),
    }
}

/// A commit made, over its first line: `3f2a9c1d0b4e · 2 files`.
pub fn committed_head(commit: &str, files: usize) -> String {
    let n = if files == 1 {
        "1 file".to_string()
    } else {
        format!("{files} files")
    };
    format!("{} · {n}", &commit[..commit.len().min(12)])
}

/// The base the review is held to and what it is the merge base with: `compared with main · base
/// b902ebf77ced → head 459c1967fe07`.
pub fn base_head(against: &str, base: &str, head: &str) -> String {
    let short = |c: &str| c[..c.len().min(12)].to_string();
    let sides = format!("base {} → head {}", short(base), short(head));
    if against.is_empty() {
        sides
    } else {
        format!("compared with {against} · {sides}")
    }
}

/// A check's name, by its id.
pub fn check_label(id: &str) -> &'static str {
    match id {
        "files" => "Files",
        "check" => "Conflicts",
        "generated" => "Generated result",
        "measured" => "Measurements",
        "hardware" => "Console runs",
        _ => "Check",
    }
}

/// What a code of the check means of an entry, in a few words.
pub fn conflict_words(code: &str) -> &'static str {
    match code {
        "not-measured" => "a function the measurements do not have",
        "unmeasured" => "a library with no measurement",
        "unreadable" => "a file that does not read",
        "set" => "a set that does not resolve",
        _ => "an entry that conflicts with a measurement",
    }
}

fn files(n: usize) -> String {
    if n == 1 {
        "1 file".into()
    } else {
        format!("{n} files")
    }
}

/// What a check found, in a line (board `Review`'s check rows); the check's own words where it
/// carries no facts.
pub fn check_note(id: &str, outcome: Outcome, found: Option<&Found>, said: &str) -> String {
    match found {
        Some(Found::Files { changed, not_plain }) => match (*changed, *not_plain) {
            (1, 0) => "1 file changed, a plain data file".into(),
            (n, 0) => format!("{} changed, each a plain data file", files(n)),
            (n, bad) => format!(
                "{} changed, {bad} not a plain file: data is plain files",
                files(n)
            ),
        },
        Some(Found::Conflicts {
            new,
            gone,
            unreadable,
            not_verified,
        }) => {
            let said = if new.is_empty() && *unreadable == 0 {
                match gone {
                    0 => "nothing conflicts with a measurement".into(),
                    n => format!("nothing new conflicts, and {n} conflicts go"),
                }
            } else if *unreadable > 0 && new.is_empty() {
                format!("{} that do not read", files(*unreadable))
            } else if new.len() == 1 {
                format!("1 new: {}", conflict_words(&new[0].code))
            } else {
                format!("{} new conflicts", new.len())
            };
            match not_verified.len() {
                0 => said,
                1 => format!("{said}; 1 reading or set is not verified"),
                n => format!("{said}; {n} readings or sets are not verified"),
            }
        }
        Some(Found::Generated {
            changed,
            added,
            gone,
            refused,
        }) => {
            if let Some(lib) = refused.first() {
                format!("the generator refuses {lib}: {} gone", files(gone.len()))
            } else {
                let lost = if gone.is_empty() && *added == 0 {
                    "none added or lost".to_string()
                } else {
                    format!("{added} added, {} lost", gone.len())
                };
                format!("{} change, {lost}", files(*changed))
            }
        }
        Some(Found::Measured { measured, files: n }) => match measured {
            Remade::Untouched => "measured/ is not changed".into(),
            Remade::Reproduces => format!(
                "{} of measured/ change, each what your store gives",
                files(*n)
            ),
            Remade::Differs => "measured/ is not what your store gives".into(),
            Remade::CannotVerify => "cannot be made again here".into(),
            Remade::Cancelled => "cancelled before it was made again".into(),
        },
        Some(Found::Hardware { runs, faults }) => match (*runs, *faults) {
            (0, 0) => "none added or changed".into(),
            (1, 0) => "1 run added or changed, its user id masked".into(),
            (n, 0) => format!("{n} runs added or changed, their user ids masked"),
            (_, f) => format!("{f} problems with the console's runs"),
        },
        None => {
            let _ = (id, outcome);
            super::plain(said)
        }
    }
}

/// What a change does, in its row's note (board `Review`: `argument 1 renamed: path → src`,
/// `added · not in the measurements`).
pub fn change_note(c: &ReviewChange, conflicts: &[&str]) -> String {
    use atlas_api::{ChangeKind, ChangeState};
    let noted = conflicts.contains(&c.subject.as_str());
    if c.kind == ChangeKind::File {
        return match c.state {
            ChangeState::Added => "a new file".into(),
            ChangeState::Removed => "the file removed".into(),
            ChangeState::Changed => {
                let parts: Vec<String> = c.fields.iter().map(field_change).collect();
                format!("the file's {}", parts.join(", "))
            }
        };
    }
    if c.is_renamed_reason() {
        let was = c.fields[0].before.as_deref().unwrap_or_default();
        return renamed_reason(was);
    }
    match c.state {
        ChangeState::Added if noted => "added · not in the measurements".into(),
        ChangeState::Added => format!("{} added", c.kind.words()),
        ChangeState::Removed => format!("{} removed", c.kind.words()),
        ChangeState::Changed => {
            let parts: Vec<String> = c.fields.iter().map(field_change).collect();
            match parts.as_slice() {
                [] => format!("{} changed", c.kind.words()),
                [one] => one.clone(),
                [first, rest @ ..] => format!("{first}, and {} more", rest.len()),
            }
        }
    }
}

/// A variable's reason kept under the new name the decompiler gave the variable.
pub fn renamed_reason(was: &str) -> String {
    format!("{} · was {}", atlas_api::RENAMED_REASON, super::plain(was))
}

/// What a change does in its row, after the file its entry is in where that is a library's
/// names/ or annotations/ (`annotations ps4 11.00 · global added`): a library's two files may hold
/// entries of the same name. A file's own row, and a set's, say it alone.
pub fn change_row_note(c: &ReviewChange, conflicts: &[&str]) -> String {
    let note = change_note(c, conflicts);
    if c.kind == atlas_api::ChangeKind::File {
        return note;
    }
    match file_area(&c.file) {
        Some(area) => format!("{area} · {note}"),
        None => note,
    }
}

/// Which of a library's files a file is: `names`, `names ps5`, `annotations ps4 11.00`; none for
/// another file.
pub fn file_area(file: &str) -> Option<String> {
    let parts: Vec<&str> = file.split('/').collect();
    match parts.as_slice() {
        ["names", _] => Some("names".into()),
        ["names", p, _] => Some(format!("names {p}")),
        ["annotations", p, fw, _] => Some(format!("annotations {p} {fw}")),
        _ => None,
    }
}

/// One part of an entry before and after: `argument 1 renamed: path → src`.
pub fn field_change(f: &atlas_api::FieldChange) -> String {
    let side = |s: &Option<String>| s.clone().unwrap_or_else(|| "nothing".into());
    let (before, after) = (side(&f.before), side(&f.after));
    let mut parts = f.field.split('.');
    let what = match (parts.next(), parts.next(), parts.next()) {
        (Some("params"), Some(n), Some(part)) => {
            let arg = n
                .parse::<usize>()
                .map(super::argument)
                .unwrap_or_else(|_| format!("argument {n}"));
            match part {
                "name" => return format!("{arg} renamed: {before} → {after}"),
                "type" => return format!("{arg} retyped: {before} → {after}"),
                other => format!("{arg}'s {other}"),
            }
        }
        (Some("function"), None, None) | (Some("name"), None, None) => {
            return format!("renamed: {before} → {after}")
        }
        (Some("returns"), None, None) => "return type".to_string(),
        (Some("ready"), None, None) => "ready".to_string(),
        (Some("see_also"), None, None) => "see also".to_string(),
        (Some("doc"), None, None) => "description".to_string(),
        _ => super::plain(&f.field),
    };
    format!("{what}: {before} → {after}")
}

/// An entry the pull request adds, as the result shows it: `+ name     sceTinyNoSuchFunction`.
pub fn added_line(field: &str, value: &str) -> String {
    let field = match field {
        "function" => "name",
        other => other,
    };
    format!("{field:<8} {value}")
}

/// What the verdict says of a pull request that is taken whole.
pub fn accept_text(changes: &[ReviewChange]) -> String {
    // A file added, removed or whose own keys change is a file, not an entry.
    let files = changes
        .iter()
        .filter(|c| c.kind == atlas_api::ChangeKind::File)
        .count();
    if files > 0 {
        let entries = changes.len() - files;
        let f = if files == 1 { "file" } else { "files" };
        let e = match entries {
            0 => "no entry".to_string(),
            1 => "1 entry".to_string(),
            n => format!("{n} entries"),
        };
        return format!(
            "It changes {files} {f} and {e}. Every check passes, and nothing else moves."
        );
    }
    let what = match changes {
        [] => "It changes no entry.".to_string(),
        [one] => {
            let note = change_note(one, &[]);
            let mut s = note.split(':').next().unwrap_or(&note).to_string();
            if let Some(first) = s.get(..1) {
                s = format!("{}{}", first.to_uppercase(), &s[1..]);
            }
            format!("{s}.")
        }
        many => format!("It changes {} entries.", many.len()),
    };
    format!("{what} Every check passes, and nothing else moves.")
}

/// What the verdict says of a pull request that is left: what its first conflict does.
pub fn reject_text(
    library: Option<&str>,
    conflict: Option<&atlas_api::Conflict>,
    refuses: bool,
) -> String {
    let lib = library.unwrap_or("the library");
    let first = match conflict {
        Some(c) if c.code == "not-measured" => {
            format!("It names a function that {lib} does not have.")
        }
        Some(c) => format!("{}: {}.", c.subject, conflict_words(&c.code)),
        None => "A check fails.".to_string(),
    };
    if refuses {
        format!("{first} Because of that the generator would stop writing this library at all.")
    } else {
        first
    }
}

/// A conflict's title in the card that says why it fails: `libSceTiny has no
/// sceTinyNoSuchFunction`.
pub fn conflict_title(c: &atlas_api::Conflict) -> String {
    match (c.code.as_str(), &c.library) {
        ("not-measured", Some(lib)) => format!("{lib} has no {}", c.subject),
        _ => format!("{}: {}", c.subject, conflict_words(&c.code)),
    }
}

/// What a name that is not measured is: its NID and that nothing has it.
pub fn not_measured_text(nid: &str) -> String {
    format!("The name hashes to the NID {nid}, and nothing measured in this library has that NID.")
}

/// The files a pull request stops being generated, in the result: `With it, these 5 files would
/// no longer be generated:`.
pub fn gone_files(n: usize) -> String {
    format!("With it, these {} would no longer be generated:", files(n))
}

/// Why one entry removes so many files.
pub fn why_gone(n: usize) -> String {
    format!(
        "One entry that conflicts with the measurements makes the generator refuse the whole library. That is why a one-line addition removes {}.",
        files(n)
    )
}

/// What the result says of what the pull request adds.
pub fn adds(kind: &str) -> String {
    format!("The pull request adds one {kind}:")
}

/// The sub-title of the result: `one rename, three files`.
pub fn result_sub(stops: bool, changed: usize) -> String {
    if stops {
        "the generator stops for this library".into()
    } else {
        format!("{} change", files(changed))
    }
}

/// The note above a difference: `include/orbis/libSceTiny.h, one line changes.`
pub fn diff_note(file: &str, lines: usize) -> String {
    let n = match lines {
        1 => "one line changes".to_string(),
        n => format!("{n} lines change"),
    };
    format!("{file}, {n}.")
}

pub const MANUAL_SOURCE: &str = "Shown as the source the page is built from.";
pub const C_AS_READ: &str = "as a reader of this image sees it.";

/// A pull request with no verdict: how many checks ended and fail, in its card (atl-107.65).
pub fn undecided_note(running: bool, ended: usize, failing: usize) -> String {
    let mut out = if running {
        format!("checking · {ended} ended")
    } else {
        "no verdict · the checks were stopped".into()
    };
    match failing {
        0 => {}
        1 => out.push_str(" · 1 fails"),
        n => out.push_str(&format!(" · {n} fail")),
    }
    out
}

pub fn checks_ended(ended: usize, all: usize) -> String {
    format!("{ended} of {all} ended")
}

/// What a verdict not said yet says: the checks that have not ended.
pub fn checking_text(pending: &[String]) -> String {
    let names: Vec<&str> = pending.iter().map(|c| check_label(c)).collect();
    format!(
        "Not ended yet: {}. The functions can be read meanwhile.",
        names.join(", ")
    )
}

/// What a review's item in the queue says: `reject · 2 checks fail`.
pub fn review_note(pass: bool, failing: usize) -> String {
    if pass {
        "accept · every check passes".into()
    } else if failing == 1 {
        "reject · 1 check fails".into()
    } else {
        format!("reject · {failing} checks fail")
    }
}

/// A change's source as said: what it is a source of, its key in the file (`params.0`) left out.
fn source_words(s: &str) -> String {
    let said = match s.split_once(": ") {
        Some((key, rest)) if !key.contains(' ') => rest,
        _ => s,
    };
    super::plain(said)
}

fn review_source_body(body: &str) -> String {
    // Model identity, image, address and the instruction are provenance, preserved verbatim.
    if let Some((prefix, provenance)) = body.split_once("model-reading ") {
        let prefix = super::plain(prefix);
        let prefix = prefix.trim();
        if prefix.is_empty() {
            format!("model-reading {provenance}")
        } else {
            format!("{prefix} model-reading {provenance}")
        }
    } else {
        super::plain(body)
    }
}

/// A review source with its target said as words instead of a storage key.
pub fn review_source_words(source: &str) -> String {
    let Some((key, body)) = source
        .split_once(": ")
        .filter(|(key, _)| !key.contains(' '))
    else {
        return review_source_body(source);
    };
    let target = if let Some(n) = key
        .strip_prefix("params.")
        .and_then(|n| n.parse::<usize>().ok())
    {
        super::argument(n)
    } else {
        match key {
            "returns" => "return type".into(),
            "entry" => "this choice".into(),
            other => super::plain(&other.replace('.', " ")),
        }
    };
    format!("{target}: {}", review_source_body(body))
}

/// Match the entry reader's scoped `for` descriptions to one flattened choice path.
pub fn review_choice_sources(field: &str, sources: &[String]) -> Vec<String> {
    sources
        .iter()
        .filter(|source| {
            // Entry flattening prefixes nested sources with their path, then describes the
            // source's `for` targets joined by " and ". Keep that scope when matching a choice.
            let Some((first, rest)) = source.split_once(": ") else {
                return false;
            };
            let (scope, targets) = if first.contains('.') {
                let Some((targets, _)) = rest.split_once(": ") else {
                    return false;
                };
                (Some(first), targets)
            } else {
                (None, first)
            };
            targets
                .split(" of ")
                .next()
                .unwrap_or(targets)
                .split(" and ")
                .any(|target| {
                    let target = scope
                        .map_or_else(|| target.to_string(), |scope| format!("{scope}.{target}"));
                    field == target
                        || field
                            .strip_prefix(&target)
                            .is_some_and(|tail| tail.starts_with('.'))
                })
        })
        .map(|source| review_source_words(source))
        .collect()
}

/// The source-only field keeps before/after provenance without exposing storage keys.
pub fn review_choice(field: &atlas_api::FieldChange) -> String {
    if field.field != "sources" {
        return field_change(field);
    }
    let side = |value: &Option<String>| {
        value
            .as_ref()
            .map(|s| {
                s.split("; ")
                    .map(review_source_words)
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_else(|| "nothing".into())
    };
    format!("Sources: {} → {}", side(&field.before), side(&field.after))
}

/// Why nothing is left to fix: the sources the entries keep.
pub fn nothing_to_fix(sources: &[String]) -> String {
    match sources {
        [] => "Every check passes: the claims are as well backed after the change as before it."
            .into(),
        [one] => format!(
            "It keeps its source ({}), so the claim is as well backed after the change as before it.",
            source_words(one)
        ),
        many => format!(
            "Each part it changes keeps its source ({}), so the claims are as well backed after the change as before it.",
            many.iter().map(|s| source_words(s)).collect::<Vec<_>>().join("; ")
        ),
    }
}

/// A review running, in its row: `Reviewing pr/name…`.
pub fn reviewing(pr: &str) -> String {
    format!("Reviewing {pr}…")
}

/// A page's blocks counted by kind (headings, paragraphs, entries, display lines), as a fold of
/// the page says them: `1 heading, 3 paragraphs and 15 entries`; nothing for none.
fn page_kinds(n: [usize; 4]) -> Vec<String> {
    const KINDS: [(&str, &str); 4] = [
        ("heading", "headings"),
        ("paragraph", "paragraphs"),
        ("entry", "entries"),
        ("display line", "display lines"),
    ];
    n.iter()
        .zip(KINDS)
        .filter(|(k, _)| **k > 0)
        .map(|(k, (one, many))| format!("{k} {}", if *k == 1 { one } else { many }))
        .collect()
}

fn and_list(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a fold of a manual page says, block by block (docs/ui/redesign.md 6: folded text is
/// honest): `1 heading and 3 paragraphs folded, all of them in the page`.
pub fn page_folded(n: [usize; 4]) -> String {
    format!(
        "{} folded, all of them in the page",
        and_list(&page_kinds(n))
    )
}

/// What the after-preview says of the blocks it leaves out: `7 more entries folded here, all of
/// them in the result`, or with several kinds `8 more folded here, 7 entries and 1 paragraph, all
/// of them in the result`.
pub fn page_more(n: [usize; 4]) -> String {
    let parts = page_kinds(n);
    match parts.as_slice() {
        [one] => {
            let (k, what) = one.split_once(' ').unwrap_or((one, ""));
            format!("{k} more {what} folded here, all of them in the result")
        }
        _ => format!(
            "{} more folded here, {}, all of them in the result",
            n.iter().sum::<usize>(),
            and_list(&parts)
        ),
    }
}

/// The facts of a declaration (board `Header`); source descriptions stay on hover.
pub fn header_fact(f: &atlas_api::HeaderFact) -> String {
    use atlas_api::{ArgPart, Element, HeaderFact};
    match f {
        HeaderFact::NameHashes { nid } => format!("The name hashes to its NID, {nid}."),
        HeaderFact::Chosen {
            element:
                Element::Argument {
                    position,
                    part: ArgPart::Name,
                },
            value,
        } => format!("Argument {} is called {value}.", position + 1),
        HeaderFact::Chosen {
            element:
                Element::Argument {
                    position,
                    part: ArgPart::Type,
                },
            value,
        } => format!("Argument {} is {value}.", position + 1),
        HeaderFact::Chosen {
            element: Element::ReturnType,
            value,
        } => format!("It returns {value}."),
        HeaderFact::Chosen { element, value } => format!("{}: {value}.", super::element(element)),
        HeaderFact::Measured { value } => super::fact(value),
        HeaderFact::Known { said, .. } => said.clone(),
        HeaderFact::Access {
            offset,
            width,
            access,
            read,
        } => {
            let how = match access.as_str() {
                "read" => "read",
                "write" => "write",
                "execute" => "execute",
                _ => access,
            };
            match read {
                Some(read) => format!("A {width}-byte {how} at {offset:+#x}, {read}."),
                None => format!("A {width}-byte {how} at {offset:+#x}."),
            }
        }
    }
}

pub fn header_place(e: &atlas_api::HeaderEvidence) -> String {
    e.source
        .as_ref()
        .map(super::by)
        .unwrap_or_else(|| super::places(&e.at))
}

#[cfg(test)]
mod review_source_tests {
    use super::*;

    #[test]
    fn each_review_choice_shows_only_sources_whose_for_covers_its_path() {
        let sources = vec![
            "returns: measurement synthetic return fact".into(),
            "params.0: name and type: reading synthetic.sprx 0x10".into(),
            "params.1: type: reading synthetic.sprx 0x20".into(),
            "doc and function: model-reading synthetic/model synthetic.sprx 0x30 ret".into(),
        ];
        assert_eq!(
            review_choice_sources("returns", &sources),
            vec![review_source_words(&sources[0])]
        );
        for field in ["params.0.name", "params.0.type"] {
            assert_eq!(
                review_choice_sources(field, &sources),
                vec![review_source_words(&sources[1])]
            );
        }
        assert_eq!(
            review_choice_sources("function", &sources),
            vec![review_source_words(&sources[3])]
        );
        // Controls: a sibling argument, a name with no source and a removed source cannot borrow one.
        for field in ["params.1.name", "params.10.type", "name"] {
            assert!(review_choice_sources(field, &sources).is_empty());
        }
        assert!(review_choice_sources("returns", &sources[1..]).is_empty());
        assert!(review_choice_sources("returns", &[]).is_empty());
    }

    #[test]
    fn review_sources_hide_storage_keys_and_keep_the_model_and_instruction() {
        let source = "params.0: name and type: model-reading example/model libSynthetic.sprx 0x10 push   rbp";
        let shown = review_source_words(source);
        assert!(shown.starts_with("argument 1:"));
        assert!(!shown.contains("params.0"));
        for part in ["example/model", "libSynthetic.sprx", "0x10", "push   rbp"] {
            assert!(shown.contains(part), "{shown}");
        }
        let field = atlas_api::FieldChange {
            field: "sources".into(),
            before: None,
            after: Some(source.into()),
        };
        let choice = review_choice(&field);
        assert!(choice.contains(&shown) && !choice.contains("params.0"));
        // Control: an actual name change keeps both C names and is not described as a source change.
        let name = atlas_api::FieldChange {
            field: "params.0.name".into(),
            before: Some("before_name".into()),
            after: Some("after_name".into()),
        };
        assert_eq!(
            review_choice(&name),
            "argument 1 renamed: before_name → after_name"
        );
    }

    /// One line of check may speak of a reading or of a whole set of numbers. The control: nothing
    /// is said where there is none.
    #[test]
    fn what_is_not_verified_is_a_reading_or_a_set() {
        let note = |not_verified: usize| {
            let found = Found::Conflicts {
                new: vec![],
                gone: 0,
                unreadable: 0,
                not_verified: vec!["a line".to_string(); not_verified],
            };
            check_note("check", Outcome::Pass, Some(&found), "")
        };
        assert!(!note(0).contains("verified"), "{}", note(0));
        assert!(note(1).ends_with("; 1 reading or set is not verified"));
        assert!(note(2).ends_with("; 2 readings or sets are not verified"));
    }
}
