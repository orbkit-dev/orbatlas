//! ATL-107.67: a global's type is held to the size the image says the global has, in the window,
//! in a submission and its dry run, and in a review. Over tiny's module with one function's body
//! and one global written here.
use super::*;

/// The function given the loop, and the bytes the loop goes over: four entries of eight.
pub(super) const SEARCHES: &str = "sceTinyLocalLoops";
const BYTES: u64 = 0x20;

/// What the loop ends at, and whether another function's word lies inside the bytes.
#[derive(Clone, Copy)]
struct Body {
    constant_end: bool,
    word_inside: bool,
}

const TABLE: Body = Body {
    constant_end: true,
    word_inside: false,
};

/// The project with [`SEARCHES`] a search over a global after everything the module holds, and
/// the global's address.
fn searching(body: Body) -> (atlas_testkit::temp::TempDir, u64) {
    over_a_global(0x40, |start, global| {
        let mut code = vec![0x48, 0x8d, 0x0d];
        code.extend_from_slice(&((global as i64 - (start + 7) as i64) as i32).to_le_bytes());
        // xor eax,eax; jmp; add rax,8; cmp rax,0x20 or cmp rax,rsi; je; cmp [rcx+rax],edi; jne
        code.extend_from_slice(&[0x31, 0xc0, 0xeb, 0x0a, 0x48, 0x83, 0xc0, 0x08]);
        code.extend_from_slice(if body.constant_end {
            &[0x48, 0x83, 0xf8, BYTES as u8]
        } else {
            &[0x48, 0x39, 0xf0, 0x90]
        });
        code.extend_from_slice(&[0x74, 0x0b, 0x39, 0x3c, 0x01, 0x75, 0xf1]);
        // mov eax,1; ret; xor eax,eax; then the word inside, or nothing; ret
        code.extend_from_slice(&[0xb8, 1, 0, 0, 0, 0xc3, 0x31, 0xc0]);
        if body.word_inside {
            // mov eax,[g+0x10]
            let next = start + code.len() as u64 + 6;
            code.extend_from_slice(&[0x8b, 0x05]);
            code.extend_from_slice(&((global as i64 + 0x10 - next as i64) as i32).to_le_bytes());
        }
        code.push(0xc3);
        code
    })
}

/// The project with the body of [`SEARCHES`] what `body` makes of its address and the address of
/// `size` bytes after everything the module holds, and that second address.
pub(super) fn over_a_global(
    size: u64,
    body: impl Fn(u64, u64) -> Vec<u8>,
) -> (atlas_testkit::temp::TempDir, u64) {
    over_a_global_of(size, |start, global| {
        vec![(SEARCHES, body(start(SEARCHES), global))]
    })
}

/// The same with the bodies of the exports `bodies` names, given where each export starts.
pub(super) fn over_a_global_of(
    size: u64,
    bodies: impl Fn(&dyn Fn(&str) -> u64, u64) -> Vec<(&'static str, Vec<u8>)>,
) -> (atlas_testkit::temp::TempDir, u64) {
    let at = std::cell::Cell::new(0);
    let dir = project_over(false, true, false, false, |mut raw| {
        let image = atlas_image::image::Image::read(raw.clone()).unwrap();
        let start = |export: &str| {
            let at = image.export_address(&atlas_shared::nid(export));
            at.unwrap_or_else(|| panic!("{export} is exported"))
        };
        let word = |raw: &[u8], at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        let half = |raw: &[u8], at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]) as usize;
        let headers: Vec<usize> = (0..half(&raw, 56))
            .map(|i| word(&raw, 32) as usize + i * half(&raw, 54))
            .filter(|h| raw[*h..*h + 4] == 1u32.to_le_bytes())
            .collect();
        // The last writable segment, made longer by the global.
        let data = *headers
            .iter()
            .filter(|h| raw[**h + 4] & 2 != 0)
            .max_by_key(|h| word(&raw, **h + 16))
            .expect("a writable segment");
        let end = word(&raw, data + 16) + word(&raw, data + 40);
        let global = end.next_multiple_of(0x40);
        assert!(headers
            .iter()
            .all(|h| word(&raw, *h + 16) < end || word(&raw, *h + 16) >= global + size));
        let long = global + size - word(&raw, data + 16);
        raw[data + 40..data + 48].copy_from_slice(&long.to_le_bytes());
        at.set(global);
        let bounds = atlas_image::callsites::Image::parse(&raw)
            .unwrap()
            .functions();
        for (export, mut code) in bodies(&start, global) {
            let start = start(export);
            let text = *headers
                .iter()
                .find(|h| {
                    let first = word(&raw, **h + 16);
                    first <= start && start < first + word(&raw, **h + 32)
                })
                .expect("the code's segment");
            let file = (word(&raw, text + 8) + start - word(&raw, text + 16)) as usize;
            let (_, last) = bounds
                .iter()
                .find(|(first, _)| *first == start)
                .expect("the function's bounds");
            let room = (last - start) as usize;
            assert!(code.len() <= room, "{} of {room} bytes", code.len());
            code.resize(room, 0x90);
            raw[file..file + room].copy_from_slice(&code);
        }
        raw
    });
    (dir, at.get())
}

fn open(dir: &atlas_testkit::temp::TempDir) -> App {
    tiny::open(dir, &support::settings()).unwrap()
}

fn variable(app: &App, at: u64, size: u64, ty: Option<&str>) -> Edit {
    let function = f(SEARCHES);
    Edit::GlobalVariable {
        source: source(app, &function),
        function,
        at,
        size,
        name: "g_synthetic_table".into(),
        ty: ty.map(Into::into),
        structure: None,
    }
}

fn command(app: &mut App, edit: Edit) -> Result<Applied, Refusal> {
    app.command(Command {
        against: app.revision(),
        edit,
    })
}

/// The refusal of `edit` in the window, which changes nothing.
fn refused(app: &mut App, edit: Edit) -> (Option<String>, String) {
    let revision = app.revision();
    let answer = command(app, edit);
    assert_eq!(app.revision(), revision);
    match answer {
        Err(Refusal::Refused { field, why }) => (field, why),
        other => panic!("{other:?}"),
    }
}

/// `edit` with every reason its function still needs, as one submission.
fn whole(app: &mut App, edit: Edit) -> Vec<Edit> {
    let function = f(SEARCHES);
    command(app, edit.clone()).unwrap();
    let mut edits = reasons(app, &function, true);
    command(app, Edit::Undo).unwrap();
    edits.insert(0, edit);
    edits
}

fn says_both(why: &str, ty: &str, at: u64) {
    assert!(why.starts_with(ty), "{why}");
    assert!(
        why.contains(&format!("the global at {at:#x} is at least 0x1c bytes")),
        "{why}"
    );
    assert!(why.contains("4 steps of 8 bytes (instruction 0x"), "{why}");
}

#[test]
fn a_smaller_type_is_refused_in_the_dry_run_the_submission_and_the_window() {
    let (dir, at) = searching(TABLE);
    let mut app = open(&dir);
    let function = f(SEARCHES);
    let right = variable(&app, at, BYTES, Some("uint64_t [4]"));
    let mut edits = {
        // The array's elements are the loop's steps, though its reads are half as wide: the bytes
        // the loop goes over are not listed as accesses, so nothing else holds the type.
        whole(&mut app, right)
    };
    let right = edits.clone();
    edits[0] = variable(&app, at, BYTES, Some("uint8_t"));
    let revision = app.revision();
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: revision,
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: edits.clone(),
            },
        })
        .unwrap();
    let Some(SubmitRefusal::Items { items }) = preview.refusal else {
        panic!("the dry run passes")
    };
    let submitted = issues(submit(&mut app, &function, edits));
    assert_eq!(app.revision(), revision);
    assert!(app.unsaved(revision).unwrap().files.is_empty());
    for items in [items, submitted] {
        let one = items
            .iter()
            .find(|i| {
                matches!(&i.item, SubmitItem::Edit { path, field }
                    if path == &[0] && field.as_deref() == Some("type"))
            })
            .unwrap_or_else(|| panic!("{items:?}"));
        says_both(&one.why, "uint8_t is 1 byte and", at);
    }
    let small = variable(&app, at, 1, Some("uint8_t"));
    let (field, why) = refused(&mut app, small);
    assert_eq!(field.as_deref(), Some("type"));
    says_both(&why, "uint8_t is 1 byte and", at);
    // Control: the same submission with a type of the global's size.
    submit(&mut app, &function, right).unwrap();

    // Control: the loop's end not in its code, nothing says the size and the type is taken.
    let (dir, at) = searching(Body {
        constant_end: false,
        ..TABLE
    });
    let mut app = open(&dir);
    let small = variable(&app, at, BYTES, Some("uint8_t"));
    let edits = whole(&mut app, small);
    submit(&mut app, &function, edits).unwrap();
}

#[test]
fn only_a_size_that_is_known_refuses_whatever_shape_the_type_has() {
    let (dir, at) = searching(TABLE);
    let mut app = open(&dir);
    let function = f(SEARCHES);
    for ty in ["void *", "uint32_t", "uint64_t [3]"] {
        let edit = variable(&app, at, BYTES, Some(ty));
        says_both(&refused(&mut app, edit).1, &format!("{ty} is "), at);
    }
    // No type, an unknown one, a structure not defined: nothing gives a size to compare.
    for ty in [
        None,
        Some("SyntheticUnknown"),
        Some("struct SyntheticOpaque"),
        Some("uint64_t [4]"),
        Some("uint64_t [6]"),
    ] {
        let edit = variable(&app, at, BYTES, ty);
        command(&mut app, edit).unwrap_or_else(|r| panic!("{ty:?}: {r}"));
        command(&mut app, Edit::Undo).unwrap();
    }
    // A pointer to the global, kept in another variable, is that variable's 8 bytes.
    let setter = f("sceTinyStateSet");
    let cursor = global_address(&app, &setter) + 8;
    let pointer = Edit::GlobalVariable {
        source: source(&app, &setter),
        function: setter,
        at: cursor,
        size: 8,
        name: "g_synthetic_cursor".into(),
        ty: Some("uint32_t *".into()),
        structure: None,
    };
    command(&mut app, pointer).unwrap();

    // A structure of one entry: refused alone, taken as an array of all four.
    let structure = Edit::ImageStructure {
        function: function.clone(),
        name: "SyntheticEntry".into(),
        size: 8,
        source: source(&app, &function),
    };
    command(&mut app, structure).unwrap();
    let instance = |app: &App, count| Edit::GlobalInstance {
        function: function.clone(),
        at,
        structure: "SyntheticEntry".into(),
        name: "g_synthetic_table".into(),
        count,
        source: source(app, &function),
    };
    for (count, ty) in [
        (1, "SyntheticEntry is 8"),
        (3, "SyntheticEntry [3] is 0x18"),
    ] {
        let edit = instance(&app, count);
        let (field, why) = refused(&mut app, edit);
        assert_eq!(field, None);
        says_both(&why, ty, at);
        assert!(why.contains("Give the structure its full size"), "{why}");
    }
    let edit = instance(&app, 4);
    command(&mut app, edit).unwrap();
    // The loop's step is the element's size, whatever the array covers (atl-107.48).
    let shrink = |size| Edit::Restructure {
        function: function.clone(),
        structure: "SyntheticEntry".into(),
        change: StructureChange::Size { size },
    };
    for size in [4, 16] {
        let why = refused(&mut app, shrink(size)).1;
        assert!(why.contains("step-not-the-element-size"), "{why}");
        assert!(why.contains("in steps of 0x8 bytes"), "{why}");
    }
    // One structure over all of it, made smaller afterwards, is the same type given.
    command(&mut app, Edit::Undo).unwrap();
    command(&mut app, shrink(BYTES)).unwrap();
    let edit = instance(&app, 1);
    command(&mut app, edit).unwrap();
    says_both(
        &refused(&mut app, shrink(16)).1,
        "SyntheticEntry is 0x10",
        at,
    );
    command(&mut app, shrink(64)).unwrap();
}

#[test]
fn a_global_annotations_split_is_not_held_to_the_whole() {
    let (dir, at) = searching(Body {
        word_inside: true,
        ..TABLE
    });
    let mut app = open(&dir);
    let function = f(SEARCHES);
    let first = variable(&app, at, 0x10, Some("uint64_t [2]"));
    // The control: whole, it is refused.
    says_both(
        &refused(&mut app, first.clone()).1,
        "uint64_t [2] is 0x10",
        at,
    );
    let second = Edit::GlobalVariable {
        source: source(&app, &function),
        function,
        at: at + 0x10,
        size: 4,
        name: "g_synthetic_rest".into(),
        ty: Some("int32_t".into()),
        structure: None,
    };
    command(&mut app, second).unwrap();
    command(&mut app, first).unwrap();
}

#[test]
fn a_type_saved_before_the_rule_reads_saves_and_is_renamed_and_only_a_new_one_is_refused() {
    let (dir, at) = searching(TABLE);
    let path = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let legacy = |ty: &str| {
        // As the file was written before: the size the type's own.
        let mut app = open(&dir);
        let edit = variable(&app, at, BYTES, Some("uint64_t [4]"));
        command(&mut app, edit).unwrap();
        command(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
        let mut doc = atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap())
            .expect("annotations");
        let global = doc["globals"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|g| g["name"] == "g_synthetic_table")
            .expect("the global");
        global["type"] = ty.into();
        global["size"] = 1.into();
        std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
    };
    legacy("uint8_t");
    let mut app = open(&dir);
    let named = |app: &App, name: &str, ty: &str| match variable(app, at, 1, Some(ty)) {
        Edit::GlobalVariable {
            function,
            at,
            size,
            ty,
            source,
            structure,
            ..
        } => Edit::GlobalVariable {
            function,
            at,
            size,
            name: name.into(),
            ty,
            source,
            structure,
        },
        other => other,
    };
    let edit = named(&app, "g_synthetic_renamed", "uint8_t");
    let edits = whole(&mut app, edit);
    submit(&mut app, &f(SEARCHES), edits).unwrap();
    command(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("g_synthetic_renamed"));
    // Nearer to the global's size, though not there, it is mended; and another type as far.
    for ty in ["int8_t", "uint32_t"] {
        let edit = named(&app, "g_synthetic_renamed", ty);
        command(&mut app, edit).unwrap_or_else(|r| panic!("{ty}: {r}"));
    }
    // The control: a type further from it than the one there is refused.
    let edit = named(&app, "g_synthetic_renamed", "int8_t");
    says_both(&refused(&mut app, edit).1, "int8_t is 1 byte", at);
}

/// The annotations file of `dir`'s project, changed past the gate.
fn rewrite(
    dir: &atlas_testkit::temp::TempDir,
    change: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) {
    let path = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&path).unwrap();
    let mut doc = atlas_choices::annotations::read(&text).unwrap();
    change(&mut doc);
    std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
}

/// `SyntheticEntry`, 8 bytes, and the change of it asked for.
fn entry(app: &App) -> Edit {
    let function = f(SEARCHES);
    Edit::ImageStructure {
        source: source(app, &function),
        function,
        name: "SyntheticEntry".into(),
        size: 8,
    }
}

fn restructure(change: StructureChange) -> Edit {
    Edit::Restructure {
        function: f(SEARCHES),
        structure: "SyntheticEntry".into(),
        change,
    }
}

#[test]
fn an_instance_saved_too_small_is_renamed_and_grown_and_not_made_smaller() {
    let (dir, at) = searching(TABLE);
    let mut app = open(&dir);
    let edit = entry(&app);
    command(&mut app, edit).unwrap();
    let edit = Edit::GlobalInstance {
        function: f(SEARCHES),
        at,
        structure: "SyntheticEntry".into(),
        name: "g_synthetic_table".into(),
        count: 4,
        source: source(&app, &f(SEARCHES)),
    };
    command(&mut app, edit).unwrap();
    command(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
    drop(app);
    rewrite(&dir, |doc| {
        let globals = doc["globals"].as_array_mut().unwrap();
        let global = globals
            .iter_mut()
            .find(|g| g["name"] == "g_synthetic_table");
        let global = global.unwrap().as_object_mut().unwrap();
        global.remove("count").expect("the count");
    });
    let mut app = open(&dir);
    // The controls: further from the 0x1c bytes than it was, before and after it grows.
    let (_, why) = refused(&mut app, restructure(StructureChange::Size { size: 4 }));
    says_both(&why, "SyntheticEntry is 4 bytes", at);
    command(&mut app, restructure(StructureChange::Size { size: 16 })).unwrap();
    let (_, why) = refused(&mut app, restructure(StructureChange::Size { size: 8 }));
    says_both(&why, "SyntheticEntry is 8 bytes", at);
    let rename = restructure(StructureChange::Rename {
        name: "SyntheticRow".into(),
        source: source(&app, &f(SEARCHES)),
    });
    command(&mut app, rename).unwrap();
}

#[test]
fn how_far_the_fields_of_a_structure_of_no_size_reach_is_no_size() {
    let (dir, at) = searching(TABLE);
    let mut app = open(&dir);
    let edit = entry(&app);
    command(&mut app, edit).unwrap();
    let field = restructure(StructureChange::Field {
        offset: 0,
        size: 4,
        name: "key".into(),
        ty: Some("uint32_t".into()),
        source: source(&app, &f(SEARCHES)),
    });
    command(&mut app, field).unwrap();
    command(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
    let spellings = ["SyntheticEntry", "struct SyntheticEntry"];
    // The control: of 8 bytes, it is refused in each spelling.
    for ty in spellings {
        let edit = variable(&app, at, BYTES, Some(ty));
        says_both(&refused(&mut app, edit).1, &format!("{ty} is 8 bytes"), at);
    }
    drop(app);
    rewrite(&dir, |doc| {
        let structures = doc["structures"].as_array_mut().unwrap();
        let entry = structures
            .iter_mut()
            .find(|s| s["name"] == "SyntheticEntry");
        let entry = entry.unwrap().as_object_mut().unwrap();
        entry.remove("size").expect("the size");
        assert_eq!(entry["fields"].as_array().unwrap().len(), 1);
    });
    let mut app = open(&dir);
    for ty in spellings {
        let edit = variable(&app, at, BYTES, Some(ty));
        command(&mut app, edit).unwrap_or_else(|r| panic!("{ty}: {r}"));
        command(&mut app, Edit::Undo).unwrap();
    }
}

#[test]
fn an_exported_object_has_the_size_its_table_gives_and_an_imported_one_none() {
    let dir = project();
    let mut app = open(&dir);
    let function = f(tiny::TINY_OBJECT_READER);
    let object = |app: &App, function: &FunctionId, library: Option<&str>, ty: &str| Edit::Object {
        function: function.clone(),
        nid: atlas_shared::nid(tiny::TINY_OBJECT),
        library: library.map(Into::into),
        name: "synthetic_counter".into(),
        ty: Some(ty.into()),
        structure: None,
        source: source(app, function),
    };
    for (ty, is) in [
        ("uint8_t", "1 byte"),
        ("int64_t", "8 bytes"),
        ("void *", "8 bytes"),
    ] {
        let edit = object(&app, &function, None, ty);
        let (field, why) = refused(&mut app, edit);
        assert_eq!(field.as_deref(), Some("type"));
        assert!(
            why.starts_with(&format!("{ty} is {is} and the exported object at 0x"))
                && why.ends_with("is 4 bytes, by the image's export table"),
            "{why}"
        );
    }
    for ty in ["int32_t", "SyntheticUnknown", "uint16_t [2]"] {
        let edit = object(&app, &function, None, ty);
        command(&mut app, edit).unwrap_or_else(|r| panic!("{ty}: {r}"));
        command(&mut app, Edit::Undo).unwrap();
    }
    // The importer's table gives no size: nothing is known there.
    let caller = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid("sceTinyCallerOne"));
    let edit = object(&app, &caller, Some(tiny::TINY), "int64_t");
    command(&mut app, edit).unwrap();
}

pub(super) fn git(repo: &std::path::Path, args: &[&str]) {
    let out = atlas_shared::git::git()
        .env("HOME", repo)
        .env("XDG_CONFIG_HOME", repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .arg("-C")
        .arg(repo)
        .args(["-c", "user.name=Tiny Owner"])
        .args(["-c", "user.email=tiny-owner@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// What a review of the working tree says the check found.
pub(super) fn reviewed(dir: &atlas_testkit::temp::TempDir) -> String {
    let mut app = open(dir);
    let started = app
        .start_job(StartJob {
            against: app.revision(),
            job: Job::ReviewChanges,
        })
        .unwrap();
    let since = std::time::Instant::now();
    loop {
        let p = started.watch.progress();
        if p.state.ended() {
            assert!(
                matches!(p.state, JobState::Succeeded { .. }),
                "{:?}\n{}",
                p.state,
                p.lines.join("\n")
            );
            break;
        }
        assert!(since.elapsed().as_secs() < 600, "the review does not end");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app.finish_job(started.id).unwrap();
    let review = app.review(app.revision()).unwrap();
    let check = review.checks.iter().find(|c| c.check == "check").unwrap();
    check.lines.join("\n")
}

#[test]
fn a_review_says_a_type_it_adds_and_not_one_that_was_there() {
    let (dir, at) = searching(TABLE);
    let repo = dir.join(tiny::REPO);
    let annotations = repo.join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let mut app = open(&dir);
    let edit = variable(&app, at, BYTES, Some("uint64_t [4]"));
    command(&mut app, edit).unwrap();
    let edit = Edit::Object {
        function: f(tiny::TINY_OBJECT_READER),
        nid: atlas_shared::nid(tiny::TINY_OBJECT),
        library: None,
        name: "synthetic_counter".into(),
        ty: Some("int32_t".into()),
        structure: None,
        source: source(&app, &f(tiny::TINY_OBJECT_READER)),
    };
    command(&mut app, edit).unwrap();
    command(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
    drop(app);
    git(&repo, &["init", "--quiet", "-b", "main"]);
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "a synthetic table"]);
    // A file written past the gate, as another tool or an older one leaves it.
    let rewrite = |change: &dyn Fn(&mut serde_json::Value)| {
        let text = std::fs::read_to_string(&annotations).unwrap();
        let mut doc = atlas_choices::annotations::read(&text).unwrap();
        let global = doc["globals"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|g| g["at"] == format!("{at:#x}"))
            .unwrap();
        change(global);
        std::fs::write(&annotations, atlas_choices::annotations::write(&doc, "")).unwrap();
    };
    rewrite(&|g| g["name"] = "g_synthetic_named".into());
    let said = reviewed(&dir);
    assert!(!said.contains("global-size"), "the control: {said}");
    rewrite(&|g| {
        g["type"] = "uint8_t".into();
        g["size"] = 1.into();
    });
    let names = repo.join(format!("names/{}.yaml", tiny::TINY));
    let good = std::fs::read_to_string(&names).unwrap();
    let mut doc = atlas_choices::names::read(&good).unwrap();
    doc["objects"][0]["type"] = "int64_t".into();
    std::fs::write(&names, atlas_choices::names::write(&doc, "")).unwrap();
    let said = reviewed(&dir);
    let new: Vec<&str> = said
        .lines()
        .filter(|l| l.starts_with("new: ") && l.contains("global-size"))
        .collect();
    assert_eq!(new.len(), 2, "{said}");
    assert!(
        new.iter().any(|l| l.contains("annotations/")
            && l.contains("its type is 1 byte and the global at")
            && l.contains("is at least 0x1c bytes")),
        "{said}"
    );
    assert!(
        new.iter()
            .any(|l| l.contains("names/") && l.contains("its type is 8 bytes")),
        "{said}"
    );
    // Committed, they are the base's: a type renamed adds no contradiction.
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "as it was"]);
    rewrite(&|g| {
        g["name"] = "g_synthetic_again".into();
        g["type"] = "int8_t".into();
    });
    let said = reviewed(&dir);
    assert!(!said.contains("global-size"), "{said}");
}

/// atl-107.69: an edit that waited for the structure it names does not replace a later edit of the
/// same global or structure: the last one listed holds. Each order's other end is the control.
#[test]
fn the_last_listed_edit_of_a_global_or_a_structure_holds_though_the_first_waited() {
    const NAME: &str = "SceSyntheticEntry";
    let (dir, at) = searching(TABLE);
    let mut app = open(&dir);
    let function = f(SEARCHES);
    let instance = Edit::GlobalInstance {
        function: function.clone(),
        at,
        structure: NAME.into(),
        name: "g_instance".into(),
        count: 4,
        source: source(&app, &function),
    };
    let mut value = variable(&app, at, BYTES, Some("uint64_t [4]"));
    let Edit::GlobalVariable { name, .. } = &mut value else {
        unreachable!()
    };
    *name = "g_value".into();
    let made = Edit::ImageStructure {
        function: function.clone(),
        name: NAME.into(),
        size: 8,
        source: source(&app, &function),
    };
    let reasons = whole(&mut app, value.clone()).split_off(1);
    let dry = |app: &App, edits: &[&Edit]| {
        app.preview_submit_function(SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: edits.iter().copied().chain(&reasons).cloned().collect(),
            },
        })
        .unwrap()
    };
    for (edits, last, other) in [
        ([&instance, &made, &value], "g_value", "g_instance"),
        ([&made, &instance, &value], "g_value", "g_instance"),
        ([&value, &instance, &made], "g_instance", "g_value"),
    ] {
        let dry = dry(&app, &edits);
        // A structure no global is an instance of any more is refused, not the edits.
        let refused = dry.refusal.map(|r| format!("{r:?}")).unwrap_or_default();
        assert!(
            !refused.contains("unknown-structure") && (last == "g_value" || refused.is_empty()),
            "{refused}"
        );
        assert!(dry.c.contains(last) && !dry.c.contains(other), "{}", dry.c);
    }

    // The structure's size, changed twice around the edit that makes it.
    let size = |size| Edit::Restructure {
        function: f(SEARCHES),
        structure: NAME.into(),
        change: StructureChange::Size { size },
    };
    for (first, last) in [(BYTES, 64), (64, BYTES)] {
        let (dir, at) = searching(TABLE);
        let mut app = open(&dir);
        let mut instance = instance.clone();
        let Edit::GlobalInstance {
            at: place, count, ..
        } = &mut instance
        else {
            unreachable!()
        };
        (*place, *count) = (at, 1);
        let edits = [size(first), made.clone(), instance, size(last)]
            .into_iter()
            .chain(reasons.clone())
            .collect();
        submit(&mut app, &function, edits).unwrap();
        let saved = saved_choices(&mut app, &dir);
        let text = String::from_utf8(saved[1].1.clone()).unwrap();
        let line = text
            .lines()
            .find(|l| l.contains(NAME) && l.contains("\"size\""))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(line.contains(&format!("\"size\":{last}")), "{line}");
    }
}
