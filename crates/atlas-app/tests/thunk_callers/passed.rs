//! A parameter that a function passes on unchanged to a system call may cite a call of the function
//! in another image (atl-107.92), over passes.c. Nothing measures the caller, as nothing measures
//! most system libraries.
use super::*;
use atlas_testkit::sce::{build_passes, build_passes_user, PASSES, PASSES_USER};
use std::path::PathBuf;

const LIBRARIES: &str = "store/ps4/firmware/11.00/system/common/lib";
const THREE: &str = "scePassesThree";
const CALLS: &str = "scePassesUserCalls";

struct Passes {
    root: TempDir,
    owner: Value,
}

fn user_file() -> String {
    format!("{PASSES_USER}.sprx")
}

fn ingested(path: &std::path::Path, library: &str) -> Value {
    let options = atlas_measure::ingest::Options {
        library: library.into(),
        firmware: Some("11.00".into()),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(path, &options).unwrap()
}

impl Passes {
    fn new() -> Self {
        Self::calling(PASSES)
    }

    /// With a caller that binds its imports to `library`.
    fn calling(library: &str) -> Self {
        let root = TempDir::new().unwrap();
        let dir = root.join(LIBRARIES);
        std::fs::create_dir_all(&dir).unwrap();
        let owner = dir.join(format!("{PASSES}.sprx"));
        std::fs::copy(build_passes(&root.join("owner")).unwrap(), &owner).unwrap();
        let user = build_passes_user(&root.join("user"), library, false).unwrap();
        std::fs::copy(user, dir.join(user_file())).unwrap();
        let passes = Self {
            owner: ingested(&owner, PASSES),
            root,
        };
        passes.write_measurement(&passes.owner);
        passes
    }

    fn write_measurement(&self, measured: &Value) {
        atlas_format::layout::write(
            &self
                .root
                .join("measured/ps4")
                .join(measured["library"].as_str().unwrap()),
            measured,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
    }

    fn user(&self) -> PathBuf {
        self.root.join(LIBRARIES).join(user_file())
    }

    fn app(&self) -> App {
        let mut inputs = atlas_app::launch::Inputs::new(
            &self.root,
            self.root.join("store"),
            support::settings(),
        );
        inputs.pinned_pages = false;
        App::open(inputs, None, PASSES, "synthetic system calls").unwrap()
    }

    /// The instruction of the caller's `function` that prints as `text`, quoted as `text`.
    fn at(&self, function: &str, text: &str) -> Source {
        let raw = std::fs::read(self.root.join("user/passes_user.oelf")).unwrap();
        let elf = atlas_image::sce::unwrap_self(raw).unwrap();
        let image = atlas_image::image::Image::read(elf).unwrap();
        let naming = atlas_decomp::listing::Naming::default();
        let nid = atlas_shared::nid(function);
        let code = atlas_decomp::listing::Decoded::export(&image, &nid).unwrap();
        let (first, last) = code.bounds().unwrap();
        let printed = |at| {
            let text = code.text(&image, &naming, at)?;
            Some(atlas_app::reading::normalize_instruction(&text))
        };
        let at = (first..=last).find(|at| printed(*at).as_deref() == Some(text));
        Source::ModelReading {
            model: MODEL.into(),
            image: user_file(),
            at: format!(
                "{:#x}",
                at.unwrap_or_else(|| panic!("no {text:?} in {function}"))
            ),
            insn: text.into(),
        }
    }

    /// The call of `name` in the caller's `function`.
    fn call(&self, function: &str, name: &str) -> Source {
        self.at(function, &format!("call {}", atlas_shared::nid(name)))
    }

    /// The faults and what is not verified of a names file with the one entry `function`.
    fn check(&self, function: Value, store: bool) -> (Vec<String>, Vec<String>) {
        let names = json!({"schema": atlas_choices::names::SCHEMA, "library": PASSES,
            "functions": [function]});
        let store = store.then(|| self.root.join("store"));
        let names = names.as_object().unwrap();
        let (faults, pending) = atlas_app::reading::faults(names, &[&self.owner], store.as_deref());
        let words = |all: Vec<atlas_choices::names::Fault>| -> Vec<String> {
            let all = all.iter();
            all.map(|f| format!("{}: {}", f.code, f.message)).collect()
        };
        (words(faults), words(pending))
    }
}

fn of(name: &str) -> FunctionId {
    FunctionId::base(PASSES, atlas_shared::nid(name))
}

/// A names entry with one more parameter than `index`, whose name and type cite `source`.
fn entry(name: &str, index: usize, source: &Source) -> Value {
    let mut source = serde_json::to_value(source).unwrap();
    source["for"] = json!(["name", "type"]);
    let mut params = vec![json!({"type": "int32_t"}); index];
    params.push(json!({"name": "cited", "type": "int32_t", "sources": [source]}));
    json!({"function": name, "params": params})
}

fn part(f: &FunctionId, index: usize, part: Part, text: &str, source: &Source) -> Edit {
    Edit::Param {
        function: f.clone(),
        index,
        part,
        text: text.into(),
        source: source.clone(),
        also: vec![],
    }
}

/// The first three parameters of [`THREE`], each named and typed by the caller's call.
fn edits(app: &App, call: &Source) -> Vec<Edit> {
    let f = of(THREE);
    let own = source(app, PASSES, THREE);
    let mut edits = vec![
        Edit::FunctionName {
            function: f.clone(),
            name: THREE.into(),
        },
        Edit::Doc {
            function: f.clone(),
            param: None,
            text: "Gives its first three arguments to a system call.".into(),
            source: own.clone(),
            also: vec![],
        },
        returns(&f, &own),
        Edit::Arity {
            function: f.clone(),
            arity: 4,
            source: own.clone(),
            also: vec![],
        },
    ];
    for (index, name, ty) in [
        (0, "name", "const char *"),
        (1, "size", "uint64_t"),
        (2, "flags", "int32_t"),
    ] {
        edits.push(part(&f, index, Part::Type, ty, call));
        edits.push(part(&f, index, Part::Name, name, call));
    }
    edits.push(part(&f, 3, Part::Type, "int32_t *", &own));
    edits.push(part(&f, 3, Part::Name, "out", &own));
    let open = reasons(app, &f, &edits, &own);
    edits.extend(open);
    edits
}

#[test]
fn parameters_passed_on_to_a_system_call_are_saved_with_a_call_in_an_image_nothing_measures() {
    let passes = Passes::new();
    let mut app = passes.app();
    let call = passes.call(CALLS, THREE);
    for index in 0..3 {
        for part in ["name", "type"] {
            let checked = ask(&app, &of(THREE), &format!("{index}.{part}"), &call);
            assert!(checked.refused.is_none(), "{index}.{part}: {checked:?}");
        }
    }
    // Quoted by the name that the same submission gives the function too.
    let Source::ModelReading {
        model, image, at, ..
    } = call.clone()
    else {
        unreachable!()
    };
    let named = Source::ModelReading {
        model,
        image,
        at,
        insn: format!("call {THREE}"),
    };
    let request = submission(&app, &of(THREE), edits(&app, &call));
    app.preview_submit_function(request).unwrap();
    let request = submission(&app, &of(THREE), edits(&app, &named));
    let result = mcp::submit_tests::submitted(&mut app, &request);
    assert_eq!(result["isError"], false, "{result}");
    let file = passes.root.join(format!("names/{PASSES}.yaml"));
    let names = atlas_choices::names::read(&std::fs::read_to_string(file).unwrap()).unwrap();
    let function = names["functions"][0].clone();
    for index in 0..3 {
        let sources = function["params"][index]["sources"].as_array().unwrap();
        assert!(!sources.is_empty());
        assert!(
            sources.iter().all(|s| s["image"] == user_file()),
            "{sources:?}"
        );
    }
    // What the published pages say of it names the caller's image.
    let published = atlas_choices::names::describe_published_sources(&function["params"][0]);
    assert!(
        published.iter().all(|s| s.contains(&user_file())),
        "{published:?}"
    );
    // check holds the saved file to the store, and says that it cannot without one.
    assert_eq!(passes.check(function.clone(), true), (vec![], vec![]));
    let (faults, pending) = passes.check(function, false);
    assert_eq!(faults, [""; 0]);
    assert!(pending
        .iter()
        .all(|p| p.starts_with("reading-not-verified: ")));
    assert!(pending.iter().filter(|p| p.contains(&user_file())).count() >= 3);
}

/// Whether the editor and check hold `source` for the parameter `index` of `name`; where they do
/// not, what both say.
fn held(passes: &Passes, name: &str, index: usize, source: &Source) -> Result<(), String> {
    let app = passes.app();
    let asked = ask(&app, &of(name), &format!("{index}.type"), source);
    let (faults, pending) = passes.check(entry(name, index, source), true);
    let Some(refused) = asked.refused else {
        assert_eq!((faults, pending), (vec![], vec![]), "{name} {index}");
        return Ok(());
    };
    let said = [faults, pending].concat();
    assert_eq!(said.len(), 1, "{name} {index}: {said:?}");
    // The editor's session has no name for the function yet, which a listing may print.
    let why = refused.message;
    let why = why.split("prints").next().unwrap();
    assert!(said[0].contains(why), "{said:?} is not {why:?}");
    Err(said[0].clone())
}

#[test]
fn a_parameter_that_the_function_reads_or_changes_itself_cites_no_caller() {
    let passes = Passes::new();
    let others = |name| passes.call("scePassesUserOthers", name);
    let own = "is not the entry's image";
    for (name, index, source, why) in [
        (THREE, 3, passes.call(CALLS, THREE), "reads rcx"),
        (
            "scePassesTwo",
            2,
            passes.call(CALLS, "scePassesTwo"),
            "reads rdx",
        ),
        (
            "scePassesChanges",
            1,
            others("scePassesChanges"),
            "changes rsi",
        ),
        (
            "scePassesSometimes",
            0,
            others("scePassesSometimes"),
            "a way ends",
        ),
    ] {
        let said = held(&passes, name, index, &source).unwrap_err();
        assert!(said.starts_with("reading-image-mismatch: "), "{said}");
        assert!(said.contains(own) && said.contains(why), "{said}");
    }
    // The controls: another parameter of the same functions at the same calls.
    for (name, index, source) in [
        (THREE, 2, passes.call(CALLS, THREE)),
        ("scePassesTwo", 1, passes.call(CALLS, "scePassesTwo")),
        ("scePassesChanges", 0, others("scePassesChanges")),
        ("scePassesItself", 0, others("scePassesItself")),
    ] {
        assert_eq!(held(&passes, name, index, &source), Ok(()));
    }
}

#[test]
fn only_a_call_of_the_function_itself_is_cited_and_quoted_as_it_is() {
    let passes = Passes::new();
    let call = passes.call(CALLS, THREE);
    assert_eq!(held(&passes, THREE, 1, &call), Ok(()));
    let jump = format!("jmp {}", atlas_shared::nid(THREE));
    let jump = passes.at("scePassesUserJumps", &jump);
    assert_eq!(held(&passes, THREE, 1, &jump), Ok(()));
    // Another function's call, beside it, and an instruction that sets an argument of its call.
    let other = passes.call(CALLS, "scePassesTwo");
    assert_eq!(held(&passes, "scePassesTwo", 1, &other), Ok(()));
    for source in [&other, &passes.at(CALLS, "mov esi, 0x4000")] {
        let said = held(&passes, THREE, 1, source).unwrap_err();
        assert!(said.contains("is no call of"), "{said}");
    }
    let mut forged = call.clone();
    if let Source::ModelReading { insn, .. } = &mut forged {
        *insn = format!("call {}", atlas_shared::nid("scePassesTwo"));
    }
    let said = held(&passes, THREE, 1, &forged).unwrap_err();
    assert!(said.starts_with("reading-instruction-mismatch: "), "{said}");
    // The same call under the same NID, bound to another library.
    let bound = Passes::calling("libSceOther");
    let said = held(&bound, THREE, 1, &bound.call(CALLS, THREE)).unwrap_err();
    assert!(said.contains("is no call of"), "{said}");
}

#[test]
fn a_call_backs_nothing_but_the_name_and_the_type_of_the_parameter() {
    let passes = Passes::new();
    let app = passes.app();
    let call = passes.call(CALLS, THREE);
    for part in ["returns", "arity", "doc", "0.doc"] {
        let checked = ask(&app, &of(THREE), part, &call);
        assert!(checked.refused.is_some(), "{part}: {checked:?}");
    }
    let also = |also: &str| {
        let ask = CheckAsk {
            of: FormFor::Part {
                function: of(THREE),
                part: "0.name".into(),
            },
            pick: call.pick(),
            also: vec![also.into()],
        };
        app.check_source(app.revision(), &ask).unwrap().refused
    };
    assert_eq!(also("0.type"), None);
    assert_eq!(also("1.type"), None);
    // One source for a parameter passed on and for one that is not, or for a return.
    assert!(also("3.type").is_some());
    assert!(also("returns").is_some());
}

#[test]
fn a_call_in_an_image_of_another_platform_or_firmware_is_refused() {
    let passes = Passes::new();
    let call = passes.call(CALLS, THREE);
    let ps5 = build_passes_user(&passes.root.join("ps5"), PASSES, true).unwrap();
    assert_eq!(held(&passes, THREE, 1, &call), Ok(()));
    let ours = std::fs::read(passes.user()).unwrap();
    std::fs::remove_file(passes.user()).unwrap();
    for (version, file) in [
        ("ps5/firmware/11.00", std::fs::read(ps5).unwrap()),
        ("ps4/firmware/10.00", ours.clone()),
    ] {
        let there = passes.root.join("store").join(version);
        let there = there.join("system/common/lib");
        std::fs::create_dir_all(&there).unwrap();
        std::fs::write(there.join(user_file()), file).unwrap();
        let mut app = passes.app();
        let request = submission(
            &app,
            &of(THREE),
            vec![
                Edit::FunctionName {
                    function: of(THREE),
                    name: THREE.into(),
                },
                part(&of(THREE), 1, Part::Type, "uint64_t", &call),
            ],
        );
        let Err(SubmitRefusal::Items { items }) = app.submit_function(request) else {
            panic!("{version} is taken")
        };
        assert!(
            items.iter().any(|i| i
                .why
                .contains("no system library of that name for ps4 11.00")),
            "{items:?}"
        );
        // The store has the firmware's libraries, so check refuses it too, as a name misspelt.
        let (faults, pending) = passes.check(entry(THREE, 1, &call), true);
        assert_eq!(pending, [""; 0]);
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].starts_with("reading-image-mismatch: "));
        assert!(faults[0].contains("no system library of that name"));
    }
    std::fs::write(passes.user(), ours).unwrap();
    assert_eq!(held(&passes, THREE, 1, &call), Ok(()));
}

/// Each edit is held to the entry as it is then, and the file once more as the batch leaves it.
#[test]
fn a_type_given_after_a_source_moves_the_register_that_the_source_is_held_to() {
    let passes = Passes::new();
    let two = "scePassesTwo";
    let call = passes.call(CALLS, two);
    let refused = |types: &[(usize, &str)]| {
        let mut app = passes.app();
        let own = source(&app, PASSES, two);
        let mut edits = vec![
            Edit::FunctionName {
                function: of(two),
                name: two.into(),
            },
            Edit::Arity {
                function: of(two),
                arity: 4,
                source: own.clone(),
                also: vec![],
            },
        ];
        // Its fourth register is passed on, and its third is read.
        for (index, ty) in types {
            let source = if *index == 3 { &call } else { &own };
            edits.push(part(&of(two), *index, Part::Type, ty, source));
        }
        let request = submission(&app, &of(two), edits);
        let Err(SubmitRefusal::Items { items }) = app.submit_function(request) else {
            panic!("a function with no texts is taken")
        };
        let why = items.into_iter().map(|i| i.why);
        why.filter(|why| why.contains("passes the parameter on"))
            .collect::<Vec<_>>()
    };
    assert_eq!(refused(&[(3, "int32_t"), (0, "int32_t")]), [""; 0]);
    let said = refused(&[(3, "int32_t"), (0, "float")]);
    assert!(!said.is_empty());
    assert!(said.iter().all(|why| why.contains("reads rdx")), "{said:?}");
}

#[test]
fn a_measured_caller_is_cited_as_one_that_nothing_measures() {
    let passes = Passes::new();
    passes.write_measurement(&ingested(&passes.user(), PASSES_USER));
    let call = passes.call(CALLS, THREE);
    let checked = ask(&passes.app(), &of(THREE), "0.type", &call);
    assert!(checked.refused.is_none(), "{checked:?}");
    let checked = ask(&passes.app(), &of(THREE), "3.type", &call);
    assert!(checked.refused.is_some());
}

#[test]
fn without_a_store_no_caller_of_a_thunk_is_refused_and_none_is_verified() {
    let fixture = Fixture::new();
    let caller = source(&fixture.app(), tiny::TINY_CALLER, "sceTinyThunkCaller");
    let mut cited = serde_json::to_value(&caller).unwrap();
    cited["for"] = json!(["returns"]);
    let faults = |part: &str| {
        let mut cited = cited.clone();
        cited["for"] = json!([part]);
        let names = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
            "functions": [{"function": "sceTinyThunk", "returns": "int32_t", "doc": "Doc.",
                "sources": [cited]}]});
        let names = names.as_object().unwrap();
        let (faults, pending) = atlas_app::reading::faults(names, &[&fixture.owner], None);
        (faults.len(), pending.len())
    };
    assert_eq!(faults("returns"), (0, 1));
    // So is a caller of any other function: whether one may be cited is read in the image.
    let ordinary = |store: bool| {
        let passes = Passes::new();
        let call = passes.call(CALLS, "scePassesTwo");
        let (faults, pending) = passes.check(entry("scePassesTwo", 2, &call), store);
        (faults.len(), pending.len())
    };
    assert_eq!(ordinary(false), (0, 1));
    assert_eq!(ordinary(true), (1, 0));
    // What no caller backs is refused with and without one.
    assert_eq!(faults("doc"), (1, 0));
}
