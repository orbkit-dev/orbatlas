//! atl-107.48: any function of an image lays an instance over the image's data, on the accesses of
//! every function of it, an array's by its index too. Over tiny's module with one function's body
//! and one table written here; the function that submits never touches the table.
use super::global_size::{git, over_a_global, over_a_global_of, reviewed, SEARCHES};
use super::*;

/// The table's elements, and the index its reader lets through.
const ELEMENT: u64 = 0x18;
const HIGHEST: u8 = 3;
const SUBMITS: &str = "sceTinyStateSet";

/// The project whose [`SEARCHES`] reads +8 and writes +0x10 of an element of a table, behind a
/// guard or none, and the table's address.
fn table(guarded: bool) -> (atlas_testkit::temp::TempDir, u64) {
    over_a_global(0x100, |start, global| {
        // cmp edi,3; ja out, or as many bytes of nothing
        let mut code = if guarded {
            vec![0x83, 0xff, HIGHEST, 0x77, 0x16]
        } else {
            vec![0x90; 5]
        };
        // mov eax,edi; imul rax,rax,0x18
        code.extend_from_slice(&[0x89, 0xf8, 0x48, 0x6b, 0xc0, ELEMENT as u8]);
        // lea rcx,[table]
        let next = start + code.len() as u64 + 7;
        code.extend_from_slice(&[0x48, 0x8d, 0x0d]);
        code.extend_from_slice(&((global as i64 - next as i64) as i32).to_le_bytes());
        // mov edx,[rcx+rax+8]; mov [rcx+rax+0x10],rdx; out: ret
        code.extend_from_slice(&[0x8b, 0x54, 0x01, 0x08, 0x48, 0x89, 0x54, 0x01, 0x10, 0xc3]);
        code
    })
}

fn open(dir: &atlas_testkit::temp::TempDir) -> App {
    tiny::open(dir, &support::settings()).unwrap()
}

/// The table laid by `by`, on an instruction of the function that reads it.
fn laid(app: &App, by: &str, at: u64, size: u64, count: u64) -> Vec<Edit> {
    let source = source(app, &f(SEARCHES));
    vec![
        Edit::ImageStructure {
            function: f(by),
            name: "SceSyntheticSlot".into(),
            size,
            source: source.clone(),
        },
        Edit::GlobalInstance {
            function: f(by),
            at,
            structure: "SceSyntheticSlot".into(),
            name: "g_synthetic_slots".into(),
            count,
            source,
        },
    ]
}

fn field(app: &App, offset: u64, size: u64, name: &str) -> Edit {
    Edit::Restructure {
        function: f(SUBMITS),
        structure: "SceSyntheticSlot".into(),
        change: StructureChange::Field {
            offset,
            size,
            name: name.into(),
            ty: None,
            source: source(app, &f(SEARCHES)),
        },
    }
}

/// `edits` with the rest [`SUBMITS`] needs, submitted for it.
fn submitted(app: &mut App, edits: Vec<Edit>) -> SubmitResult {
    let function = f(SUBMITS);
    let mut all = edits;
    all.extend(reasons(app, &function, true));
    submit(app, &function, all)
}

fn why(items: &[SubmitIssue]) -> String {
    let all: Vec<&str> = items.iter().map(|i| i.why.as_str()).collect();
    all.join("\n")
}

#[test]
fn a_function_that_never_touches_a_table_lays_it_and_its_count_s_guard_is_said() {
    let (dir, at) = table(true);
    let mut app = open(&dir);
    let mut edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    edits.push(field(&app, 8, 4, "state"));
    edits.push(field(&app, 0x10, 8, "last"));
    let done = submitted(&mut app, edits).unwrap();
    assert!(done.message.contains("an array of 4"), "{}", done.message);
    assert!(done
        .message
        .contains("its count is a choice; a guard in fn_"));
    assert!(
        done.message.contains("reach 4 elements"),
        "{}",
        done.message
    );

    // The controls: another count is said to differ, and no guard says it is unknown.
    let (dir, at) = table(true);
    let mut app = open(&dir);
    let edits = laid(&app, SUBMITS, at, ELEMENT, 5);
    let done = submitted(&mut app, edits).unwrap();
    assert!(done.message.contains("reach 4 elements, not 5"));
    let (dir, at) = table(false);
    let mut app = open(&dir);
    let edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    let done = submitted(&mut app, edits).unwrap();
    assert!(done.message.contains("what it rests on is unknown"));
    assert!(!done.message.contains("a guard in"), "{}", done.message);
}

/// A console's run is laid over no structure of the image's own, so nothing could hold a model's
/// claim to it: the type of such a field cites no run (atl-107.94). The control is a reading.
#[test]
fn a_field_of_the_image_s_own_structure_cites_no_run() {
    let typed = |by: fn(Source) -> Source| {
        let (dir, at) = table(true);
        let mut app = open(&dir);
        let (function, read) = (f(SEARCHES), source(&app, &f(SEARCHES)));
        let mut edits = laid(&app, SEARCHES, at, ELEMENT, 4);
        edits.push(Edit::Restructure {
            function: function.clone(),
            structure: "SceSyntheticSlot".into(),
            change: StructureChange::Field {
                offset: 8,
                size: 4,
                name: "state".into(),
                ty: None,
                source: read.clone(),
            },
        });
        edits.push(Edit::GlobalField {
            function: function.clone(),
            at,
            offset: 8,
            size: 4,
            part: Part::Type,
            text: "uint32_t".into(),
            source: by(read),
        });
        edits.extend(reasons(&app, &function, true));
        let edits = of_the_resulting_c(&app, &function, edits);
        submit(&mut app, &function, edits)
    };
    typed(|read| read).unwrap();
    let refusal = typed(|_| Source::ModelRun {
        model: "synthetic/model".into(),
        run: "no-such-run".into(),
        tag: "no-such-tag".into(),
    });
    let Err(SubmitRefusal::Items { items }) = refusal else {
        panic!("{refusal:?}");
    };
    let said = why(&items);
    assert!(said.contains("a structure's field in names/"), "{said}");
}

/// atl-107.84: a function gives an element's address to another, which gives it to a third, which
/// alone reads +8 of it: a field begins there, and an instruction of the third may be cited for it.
/// The controls: a field where it touches nothing, and the same field where the address given is of
/// no element.
#[test]
fn an_element_is_laid_out_by_what_the_function_it_is_given_to_does() {
    const GIVEN: &str = "sceTinyPassesFieldComputed";
    const USES: &str = "sceTinyPassesField";
    let project = |given: [u8; 4]| {
        over_a_global_of(0x100, |starts, global| {
            let start = starts(SEARCHES);
            // cmp edi,3; ja out; mov eax,edi; imul rax,rax,0x18
            let mut code = vec![0x83, 0xff, HIGHEST, 0x77, 0x16, 0x89, 0xf8];
            code.extend_from_slice(&[0x48, 0x6b, 0xc0, ELEMENT as u8]);
            // lea rcx,[table]; `given`; jmp to the function given it; out: ret
            let to = |target: u64, from: u64, opcode: &[u8]| {
                let next = from + opcode.len() as u64 + 4;
                let gone = (target as i64 - next as i64) as i32;
                [opcode, &gone.to_le_bytes()].concat()
            };
            let taken = to(global, start + code.len() as u64, &[0x48, 0x8d, 0x0d]);
            code.extend_from_slice(&taken);
            code.extend_from_slice(&given);
            let gone = to(starts(GIVEN), start + code.len() as u64, &[0xe9]);
            code.extend_from_slice(&gone);
            code.push(0xc3);
            let on = to(starts(USES), starts(GIVEN), &[0xe9]);
            vec![(SEARCHES, code), (GIVEN, on)]
        })
    };
    let edits = |app: &App, at: u64, fields: &[(u64, u64, &str)]| {
        let mut edits = laid(app, SUBMITS, at, ELEMENT, 4);
        edits.extend(
            fields
                .iter()
                .map(|&(o, size, name)| field(app, o, size, name)),
        );
        let cited = source(app, &f(USES));
        for edit in &mut edits {
            if let Edit::ImageStructure { source, .. }
            | Edit::GlobalInstance { source, .. }
            | Edit::Restructure {
                change: StructureChange::Field { source, .. },
                ..
            } = edit
            {
                *source = cited.clone();
            }
        }
        edits
    };
    let used = [(8, 8, "path")];
    // lea rdi,[rcx+rax]
    let (dir, at) = project([0x48, 0x8d, 0x3c, 0x01]);
    let mut app = open(&dir);
    let wrong = edits(&app, at, &[(0xc, 4, "nothing")]);
    let said = why(&issues(submitted(&mut app, wrong)));
    assert!(said.contains("field-not-at-an-access-start"), "{said}");
    let right = edits(&app, at, &used);
    let done = submitted(&mut app, right).unwrap();
    assert!(
        done.message.contains("through the calls"),
        "{}",
        done.message
    );

    // lea rdi,[rsi+rax]
    let (dir, at) = project([0x48, 0x8d, 0x3c, 0x06]);
    let mut app = open(&dir);
    let nothing = edits(&app, at, &used);
    let said = why(&issues(submitted(&mut app, nothing)));
    assert!(said.contains("is outside function"), "{said}");
}

#[test]
fn what_the_accesses_do_not_support_stays_refused() {
    let (dir, at) = table(true);
    let mut app = open(&dir);
    let revision = app.revision();
    // A step of another size, and what to do about it.
    let edits = laid(&app, SUBMITS, at, 0x20, 4);
    let said = why(&issues(submitted(&mut app, edits)));
    assert!(said.contains("step-not-the-element-size"), "{said}");
    assert!(said.contains("Give the structure 0x18 bytes"), "{said}");
    // A field where no access began.
    let mut edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    edits.push(field(&app, 4, 4, "nothing"));
    let said = why(&issues(submitted(&mut app, edits)));
    assert!(said.contains("field-not-at-an-access-start"), "{said}");
    // Data no function of the image touches: the source supports nothing there, whoever reads it.
    let mut edits = laid(&app, SUBMITS, at + 0x78, ELEMENT, 4);
    let said = why(&issues(submitted(&mut app, edits.clone())));
    assert!(said.contains("is outside function"), "{said}");
    let own = source(&app, &f(SUBMITS));
    for edit in &mut edits {
        if let Edit::ImageStructure { source, .. } | Edit::GlobalInstance { source, .. } = edit {
            *source = own.clone();
        }
    }
    let said = why(&issues(submitted(&mut app, edits)));
    assert!(said.contains("no-access-in-range"), "{said}");
    assert_eq!(app.revision(), revision);
}

#[test]
fn only_an_instance_and_its_types_are_any_function_s() {
    let (dir, at) = table(true);
    let mut app = open(&dir);
    // One value there, and a structure nothing is of, stay choices of a function that refers to
    // them, whatever backs them.
    let own = source(&app, &f(SUBMITS));
    let one = Edit::GlobalVariable {
        function: f(SUBMITS),
        at: at + 8,
        size: 4,
        name: "g_synthetic_word".into(),
        ty: Some("uint32_t".into()),
        source: own.clone(),
        structure: None,
    };
    let alone = Edit::ImageStructure {
        function: f(SUBMITS),
        name: "SceSyntheticAlone".into(),
        size: 8,
        source: own,
    };
    for edit in [one, alone] {
        let said = why(&issues(submitted(&mut app, vec![edit])));
        assert!(said.contains("not referenced by function"), "{said}");
    }
    let edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    submitted(&mut app, edits).unwrap();
    // Taken away, it is a choice of the function that refers to it.
    let gone = Edit::GlobalInstance {
        function: f(SUBMITS),
        at,
        structure: String::new(),
        name: String::new(),
        count: 1,
        source: source(&app, &f(SUBMITS)),
    };
    let said = why(&issues(submit(&mut app, &f(SUBMITS), vec![gone])));
    assert!(said.contains("not referenced by function"), "{said}");
}

/// What stands at the table's address is not another function's to change (atl-107.48): neither one
/// value, by laying the table over it, nor the table, by its name or its count.
#[test]
fn a_function_that_never_touches_a_global_there_already_neither_replaces_nor_changes_it() {
    let (dir, at) = table(true);
    let mut app = open(&dir);
    let command = |app: &mut App, edit| {
        app.command(Command {
            against: app.revision(),
            edit,
        })
    };
    let word = Edit::GlobalVariable {
        function: f(SEARCHES),
        at,
        size: 4,
        name: "g_owner_word".into(),
        ty: None,
        source: source(&app, &f(SEARCHES)),
        structure: None,
    };
    let file = |app: &App| {
        let state = app.module_state(app.revision(), tiny::TINY);
        format!("{:?}", state.unwrap())
    };
    let refused = |app: &mut App, edits: Vec<Edit>| {
        let (revision, before) = (app.revision(), file(app));
        let said = why(&issues(submitted(app, edits)));
        assert!(
            said.contains("changed entry is not referenced by function"),
            "{said}"
        );
        assert_eq!((app.revision(), file(app)), (revision, before));
    };
    command(&mut app, word).unwrap();
    let edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    refused(&mut app, edits);
    // The control: the word taken away, the same submission lays the table.
    command(&mut app, Edit::Undo).unwrap();
    let edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    submitted(&mut app, edits.clone()).unwrap();
    for (new, elements) in [("g_synthetic_slots", 2), ("g_synthetic_renamed", 4)] {
        let mut edit = edits[1].clone();
        if let Edit::GlobalInstance { name, count, .. } = &mut edit {
            (*name, *count) = (new.into(), elements);
        }
        refused(&mut app, vec![edit]);
    }
    // Nor is the structure that is there: a field of it, whatever reads it.
    let field = field(&app, 8, 4, "state");
    refused(&mut app, vec![field]);
}

#[test]
fn a_source_names_the_functions_that_access_the_table_where_it_is_in_none() {
    let (dir, at) = table(true);
    let mut app = open(&dir);
    let mut edits = laid(&app, SUBMITS, at, ELEMENT, 4);
    let elsewhere = source(&app, &f("sceTinyStateGet"));
    for edit in &mut edits {
        if let Edit::GlobalInstance { source, .. } = edit {
            *source = elsewhere.clone();
        }
    }
    let said = why(&issues(submitted(&mut app, edits)));
    let reads = app
        .function_c(app.revision(), &f(SEARCHES))
        .unwrap()
        .address;
    assert!(said.contains(&format!("(fn_{reads:x};")), "{said}");
    assert!(said.contains("Cite an instruction of a function that accesses the data"));
}

#[test]
fn check_a_review_and_a_window_s_edit_hold_the_array_by_the_same_rule() {
    let (dir, at) = table(true);
    let mut app = open(&dir);
    let command = |app: &mut App, edit| {
        app.command(Command {
            against: app.revision(),
            edit,
        })
    };
    let edits = laid(&app, SEARCHES, at, 0x20, 4);
    command(&mut app, edits[0].clone()).unwrap();
    let refused = command(&mut app, edits[1].clone()).unwrap_err().to_string();
    assert!(refused.contains("step-not-the-element-size"), "{refused}");
    command(&mut app, Edit::Undo).unwrap();
    for edit in laid(&app, SEARCHES, at, ELEMENT, 4) {
        command(&mut app, edit).unwrap();
    }
    // The global's panel says what the count rests on.
    let c = app.function_c(app.revision(), &f(SEARCHES)).unwrap();
    let is_the_table = |s: &Option<Subject>| matches!(s, Some(Subject::Global { address }) if (at..at + 4 * ELEMENT).contains(address));
    let token = (c.lines.iter().enumerate())
        .find_map(|(line, l)| {
            let token = l.tokens.iter().position(|t| is_the_table(&t.subject))?;
            Some(TokenAt {
                function: f(SEARCHES),
                line,
                token,
            })
        })
        .unwrap_or_else(|| panic!("{c:?}"));
    let from = app.global_proposal(app.revision(), &token).unwrap().from;
    assert!(from.contains("an array of 4 of the structure"), "{from}");
    assert!(from.contains("its count is a choice; a guard in"), "{from}");
    command(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
    drop(app);
    let repo = dir.join(tiny::REPO);
    git(&repo, &["init", "--quiet", "-b", "main"]);
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "a synthetic table"]);

    let path = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let checked = |store: Option<std::path::PathBuf>| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let check = atlas_app::commands::check::Check {
            positional: vec![path.to_string_lossy().into_owned()],
            no_store: store.is_none(),
            store,
            ..Default::default()
        };
        let mut io = atlas_app::commands::Io {
            out: &mut out,
            err: &mut err,
        };
        let code = atlas_app::commands::check::check(&check, &support::settings(), &mut io);
        (code, String::from_utf8([out, err].concat()).unwrap())
    };
    let store = || Some(dir.join("store"));
    let (code, said) = checked(store());
    assert_eq!(code, 0, "{said}");
    // The review's own control: a name changed is reviewed, and the array holds.
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("g_synthetic_slots", "g_synthetic_named"),
    )
    .unwrap();
    let said = reviewed(&dir);
    assert!(!said.contains("step-not-the-element-size"), "{said}");
    // The control: the saved structure made another size is refused, on the image of the store.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut doc = atlas_choices::annotations::read(&text).unwrap();
    let slot = (doc["structures"].as_array_mut().unwrap().iter_mut())
        .find(|s| s["name"] == "SceSyntheticSlot")
        .unwrap();
    slot["size"] = 0x20.into();
    std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
    let (code, said) = checked(store());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("step-not-the-element-size"), "{said}");
    let said = reviewed(&dir);
    let new = |l: &str| l.starts_with("new: ") && l.contains("step-not-the-element-size");
    assert!(said.lines().any(new), "{said}");
    // Without a store its steps are not read, and refuse nothing.
    let (code, said) = checked(None);
    assert_eq!(code, 0, "{said}");
}
