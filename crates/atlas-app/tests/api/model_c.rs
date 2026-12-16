use super::*;
use atlas_decomp::ghidra_facts::{core, Described, Shape, Source};

fn card(name: &str, shape: Option<Shape>) -> TypeCard {
    super::super::type_card(name, |n| {
        Ok(if n == name && shape.is_some() {
            Some(Described {
                name: name.into(),
                shape: shape.clone().unwrap(),
                from: "synthetic declaration".into(),
                source: Source::Annotations,
            })
        } else {
            core(n)
        })
    })
    .unwrap()
}

fn line(tokens: &[(TokenKind, &str)]) -> CodeLine {
    CodeLine {
        tokens: tokens
            .iter()
            .map(|(kind, text)| atlas_api::Token {
                kind: *kind,
                text: (*text).into(),
                subject: None,
                value: None,
                said: None,
            })
            .collect(),
        calls: vec![],
        addresses: vec![],
    }
}

#[test]
fn pinned_core_types_have_width_correct_spellings_with_missing_mapping_control() {
    let root = atlas_testkit::pins::ghidra().unwrap();
    let source = std::fs::read_to_string(
        root.join("src/Ghidra/Features/Decompiler/src/decompile/cpp/sleigh_arch.cc"),
    )
    .unwrap();
    let expected: Vec<_> = source
        .lines()
        .filter_map(|line| {
            let args = line.trim().strip_prefix("types->setCoreType(\"")?;
            let (name, args) = args.split_once('\"')?;
            let mut args = args.trim_start_matches(',').split(',');
            let width: u64 = args.next()?.parse().unwrap();
            let kind = args.next()?;
            // These have accepted, width-equivalent spellings; wide floats and code do not.
            let to = match (kind, width, name) {
                (_, _, "void" | "bool" | "char") => return None,
                ("TYPE_INT", 1 | 2 | 4 | 8, _) => format!("int{}_t", width * 8),
                ("TYPE_UINT" | "TYPE_UNKNOWN", 1 | 2 | 4 | 8, _) => {
                    format!("uint{}_t", width * 8)
                }
                ("TYPE_FLOAT", 4, _) => "float".into(),
                ("TYPE_FLOAT", 8, _) => "double".into(),
                _ => return None,
            };
            assert_eq!(
                atlas_shared::types::type_size(&to, &std::collections::BTreeMap::new()),
                Some(width)
            );
            Some((name, to))
        })
        .collect();
    assert_eq!(
        expected.len(),
        16,
        "the pinned CLI core-type table is present"
    );
    let complete = |table: &[(&str, &str)]| {
        expected
            .iter()
            .all(|(name, to)| table.contains(&(*name, to.as_str())))
    };
    assert!(complete(TYPES));
    let removed: Vec<_> = TYPES
        .iter()
        .copied()
        .filter(|(name, _)| *name != "xunknown8")
        .collect();
    assert!(
        !complete(&removed),
        "control: omitting an emitted built-in is detected"
    );
    for (name, expected) in expected {
        let raw = line(&[(TokenKind::Type, name)]);
        assert_eq!(model_c_line(&raw, &[card(name, None)]), expected);
        assert_ne!(
            name, expected,
            "control: raw decompiler spelling is unsupported"
        );
    }
}

#[test]
fn decompiled_structure_and_typedef_collisions_keep_their_declared_identity() {
    use atlas_decomp::decomp::{Decomp, Decompiler};
    use atlas_image::{
        ghidra_image::binary_image,
        image::{Image, Naming},
    };

    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let module = atlas_testkit::sce::build(&dir, &[]).unwrap();
    let bytes = std::fs::read(module).unwrap();
    let sha = atlas_testkit::sha256(&bytes);
    let image = Image::read(bytes).unwrap();
    let name = "fnTwoArgs";
    let nid = atlas_testkit::nid(name);
    let address = image.export_address(&nid).unwrap();
    let naming = Naming {
        names: [(nid, name.into())].into_iter().collect(),
        ..Default::default()
    };
    let mut d = Decompiler::new(Decomp::at(&atlas_testkit::pins::ghidra().unwrap()));
    d.open(
        &sha,
        binary_image(&image, &naming),
        vec![
            "parse line struct undefined8 { int4 member; };".into(),
            "parse line typedef int8 undefined4;".into(),
            "parse line extern undefined4 fnTwoArgs(undefined8 *value, int4 count);".into(),
        ],
    );
    let actual = d.decompile(&sha, address).unwrap();
    assert!(actual.c.contains("undefined8 *"), "{}", actual.c);
    assert!(actual.c.contains("undefined4"), "{}", actual.c);
    // Use the real header's type tokens, including the structure's discarded tag keyword.
    let raw = line(
        &actual
            .tokens
            .iter()
            .filter(|t| t.kind == atlas_decomp::decomp::TokenKind::Type)
            .map(|t| (TokenKind::Type, t.text.as_str()))
            .collect::<Vec<_>>(),
    );
    let declared = [
        card(
            "undefined8",
            Some(Shape::Structure {
                size: 4,
                members: vec![],
            }),
        ),
        card("undefined4", Some(Shape::Typedef { to: "int8".into() })),
        card("int4", None),
    ];
    let rendered = model_c_line(&raw, &declared);
    assert!(rendered.contains("undefined8"));
    assert!(rendered.contains("undefined4"));
    let lost = [
        card("undefined8", None),
        card("undefined4", None),
        card("int4", None),
    ];
    assert_ne!(
        rendered,
        model_c_line(&raw, &lost),
        "control: treating the declarations as built-ins changes their identities"
    );
}

#[test]
fn declared_structure_and_typedef_collisions_and_explicit_tags_keep_their_names() {
    for (name, shape) in [
        (
            "undefined8",
            Shape::Structure {
                size: 16,
                members: vec![],
            },
        ),
        ("undefined4", Shape::Typedef { to: "int8".into() }),
        (
            "int4",
            Shape::Enum {
                size: 8,
                values: vec![],
            },
        ),
    ] {
        let raw = line(&[(TokenKind::Type, name), (TokenKind::Syntax, " *")]);
        assert_eq!(
            model_c_line(&raw, &[card(name, Some(shape))]),
            format!("{name} *")
        );
        assert_ne!(
            model_c_line(&raw, &[card(name, None)]),
            format!("{name} *"),
            "control: the same spelling as a built-in is mapped"
        );
    }
    let types = [card("undefined8", None)];
    for tag in ["struct", "union", "enum"] {
        let text = format!("const {tag} undefined8 *");
        assert_eq!(
            model_c_line(&line(&[(TokenKind::Type, &text)]), &types),
            text
        );
        let split = line(&[
            (TokenKind::Keyword, tag),
            (TokenKind::Syntax, " "),
            (TokenKind::Type, "undefined8"),
            (TokenKind::Syntax, " *"),
        ]);
        assert_eq!(model_c_line(&split, &types), format!("{tag} undefined8 *"));
    }
}
