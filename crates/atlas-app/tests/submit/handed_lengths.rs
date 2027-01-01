//! A structure's size by the constant length the library hands on with its pointer (atl-107.95),
//! through the commands and the submission gate. Tiny's reading is written here: a number set at
//! the first instruction of a function that takes a pointer, and handed on with it.
use super::*;
use atlas_format::reach::{self, Access, Argument, Counts, Direction, Function, Length, Reach};

const TAKES: &str = "sceTinyTakesBuffer";

fn layout() -> String {
    format!("{}:{}:arg0", tiny::TINY, atlas_shared::nid(TAKES))
}

/// The address `source`, a reading, cites.
fn address(source: &Source) -> u64 {
    let Source::ModelReading { at, .. } = source else {
        panic!("a model's reading")
    };
    u64::from_str_radix(at.trim_start_matches("0x"), 16).unwrap()
}

/// The project where [`TAKES`] writes 4 bytes through its argument and hands that on with `bytes`,
/// set at the instruction [`source`] cites; and that citation.
fn opened(bytes: u64) -> (atlas_testkit::temp::TempDir, App, Source) {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let cited = source(&app, &f(TAKES));
    drop(app);
    let at = address(&cited);
    let root = dir.join(tiny::REPO).join("measured/ps4");
    let measured = atlas_format::layout::read(&root, tiny::TINY).unwrap();
    let image = &measured["image"];
    let reading = Reach {
        image: image["name"].as_str().unwrap().into(),
        sha256: image["sha256"].as_str().unwrap().into(),
        method: "the code read (written for the tests)".into(),
        assumes: "a synthetic image".into(),
        task: "atl-107.95".into(),
        counts: Counts {
            exports: 1,
            read: 1,
            no_extent: 0,
        },
        ceilings: Default::default(),
        functions: vec![Function {
            address: at,
            nids: vec![atlas_shared::nid(TAKES)],
            arguments: vec![Argument {
                arg: 0,
                lost: ["stored".to_string()].into(),
                accesses: vec![Access {
                    offset: 0,
                    width: 4,
                    access: Direction::Write,
                    at,
                    function: at,
                    fill: None,
                    steps: Vec::new(),
                    through: Vec::new(),
                }],
                handed: Vec::new(),
                copies: Vec::new(),
                lengths: vec![Length {
                    offset: 0,
                    bytes,
                    parameter: 1,
                    set: vec![at],
                    data: None,
                    at: at + 1,
                    function: at,
                    through: Vec::new(),
                }],
                own_copy: vec![],
            }],
        }],
    };
    let text = reach::render(tiny::TINY, &reading, &"0".repeat(64)).unwrap();
    std::fs::write(reach::library_file(&root, tiny::TINY), text).unwrap();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    (dir, app, cited)
}

fn named(source: &Source) -> Edit {
    Edit::Structure {
        layout: layout(),
        name: "SceSyntheticHanded".into(),
        source: source.clone(),
    }
}

fn sized(size: u64, source: &Source) -> Edit {
    Edit::StructureSize {
        layout: layout(),
        size,
        source: source.clone(),
    }
}

fn command(app: &mut App, edit: Edit) -> Result<(), Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|_| ())
}

/// The refusal's field and words.
fn refused(app: &mut App, edit: Edit) -> (String, String) {
    match command(app, edit).unwrap_err() {
        Refusal::Refused { field, why } => (field.unwrap_or_default(), why),
        other => panic!("another refusal: {other:?}"),
    }
}

/// A structure without a size gets the cited one and filler to it, and the shown layout says whose
/// word it is. The controls: no name yet, another number, another instruction, and no number at
/// all.
#[test]
fn a_size_is_set_by_the_length_a_reading_cites() {
    let (_dir, mut app, cited) = opened(0x10);
    let first = refused(&mut app, sized(16, &cited));
    assert!(first.1.contains("name the structure first"), "{first:?}");
    command(&mut app, named(&cited)).unwrap();
    let shown = |app: &App| app.layout(app.revision(), &layout()).unwrap();
    assert!(shown(&app).opaque);

    let (field, why) = refused(&mut app, sized(24, &cited));
    assert_eq!(field, "size");
    assert!(why.contains("hands on 0x10 (16)"), "{why}");
    // Another instruction of the same function: a true reading, and of no number.
    let listing = app.listing(app.revision(), &f(TAKES)).unwrap();
    let line = listing
        .lines
        .iter()
        .filter(|l| l.address.is_some())
        .nth(1)
        .unwrap();
    let mut other = cited.clone();
    if let Source::ModelReading { at, insn, .. } = &mut other {
        *at = format!("{:#x}", line.address.unwrap());
        *insn = atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        );
    }
    let (field, why) = refused(&mut app, sized(16, &other));
    assert_eq!(field, "source");
    assert!(why.contains("no constant number set at"), "{why}");
    assert!(shown(&app).opaque, "a refused size changes nothing");

    command(&mut app, sized(16, &cited)).unwrap();
    let laid = shown(&app);
    assert!(!laid.opaque);
    let fields: Vec<(u64, &str)> = laid.fields.iter().map(|f| (f.offset, &*f.ty)).collect();
    assert_eq!(fields, [(0, "uint8_t[16]")]);
    let steps = format!("{:?}", app.layout_steps(app.revision(), &layout()).unwrap());
    assert!(steps.contains("as cited"), "{steps}");
}

/// The gate names the edit it refuses, and holds the size to the code as the command does.
#[test]
fn a_submission_is_refused_at_the_size_that_is_not_handed_on() {
    let (_dir, mut app, cited) = opened(0x10);
    let mut of = |size: u64| {
        let edits = vec![named(&cited), sized(size, &cited)];
        let items = issues(submit(&mut app, &f(TAKES), edits));
        let said = items.iter().map(|i| format!("{i:?}"));
        said.filter(|i| i.contains("hands on")).count()
    };
    // What is left of the function is refused in both; the size only where it is another.
    assert_eq!((of(24), of(16)), (1, 0));
}
