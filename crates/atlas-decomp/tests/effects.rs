// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-29, ATL-30: what a function's instructions do with values, over tiny.c built with
//! -DTINY_DEVICE by the pinned LLVM: sceTinyDeviceSize passes tiny_device_init to pthread_once and
//! returns tiny_device_size; tiny_device_init stores open's results, gives open the buffer snprintf
//! writes "/dev/tiny%d" into, and calls exit, ud2 after. ⚠ A missing tool is a failure, never a
//! skip. Every check with its control.

use atlas_decomp::effects::{self, Value};
use atlas_image::image::{Image, Jump};
use atlas_testkit::nid;

const CALLS: [&str; 6] = [
    "sceTinyDeviceSize",
    "open",
    "snprintf",
    "ioctl",
    "exit",
    "pthread_once",
];

fn image() -> Image {
    let dir = std::env::temp_dir().join(format!("atlas-decomp-effects-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let module = atlas_testkit::sce::build_exporting(
        &dir,
        &[
            "-DTINY_DEVICE",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &CALLS,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(module).expect("tiny.oelf");
    let _ = std::fs::remove_dir_all(&dir);
    Image::read(raw).expect("tiny's image")
}

/// Whether `jump` leads to the export `name`.
fn to(jump: &Option<Jump>, name: &str) -> bool {
    matches!(jump, Some(Jump::Export { nids, .. }) if nids.contains(&nid(name)))
}

#[test]
fn a_function_s_values_are_read_from_its_instructions() {
    let image = image();
    let size = image
        .export_address(&nid("sceTinyDeviceSize"))
        .expect("exported");
    let e = effects::of(&image, size).expect("its effects");
    // pthread_once is given the once word and tiny_device_init, both by their address.
    let once = e
        .calls
        .iter()
        .find(|c| to(&c.jump, "pthread_once"))
        .expect("pthread_once called");
    let (Value::Address(word), Value::Address(init)) = (&once.args[0], &once.args[1]) else {
        panic!("{:?}", once.args)
    };
    assert!(image.unexported(*init).is_some(), "{init:#x}");
    // It returns the word it reads last.
    let [ret] = e.returns.as_slice() else {
        panic!("{:?}", e.returns)
    };
    let Value::Global { at: kept, width: 8 } = ret.value else {
        panic!("{ret:?}")
    };
    assert!(ret.written_at.is_some_and(|w| w < ret.at));
    assert_ne!(*word, kept);

    let e = effects::of(&image, *init).expect("tiny_device_init's effects");
    let opens: Vec<u64> = e
        .calls
        .iter()
        .filter(|c| to(&c.jump, "open"))
        .map(|c| c.at)
        .collect();
    assert_eq!(3, opens.len(), "{:?}", e.calls);
    // Each open is given the frame's buffer snprintf writes "/dev/tiny%d" into just before.
    for at in &opens {
        let open = e.call(*at).expect("the call");
        let Value::Frame(buffer) = &open.args[0] else {
            panic!("{:?}", open.args)
        };
        let writer = e.calls.iter().rfind(|c| c.at < *at).expect("a call before");
        assert!(to(&writer.jump, "snprintf"), "{writer:?}");
        assert_eq!(Some(&Value::Frame(buffer.clone())), writer.args.first());
        assert!(
            matches!(&writer.args[2], Value::String { text, .. } if text == "/dev/tiny%d"),
            "{:?}",
            writer.args
        );
        assert!(!open.noreturn);
    }
    // Six stores of open's results: tiny_device_fd three times, each cell once.
    let results: Vec<_> = e
        .stores
        .iter()
        .filter(|s| matches!(s.value, Value::Result { call } if opens.contains(&call)))
        .collect();
    assert_eq!(6, results.len(), "{:?}", e.stores);
    // The controls: tiny_device_fd's -1 and tiny_device_mode's 7 are constants, and the size is
    // read from the frame, no call's result.
    let constants: Vec<u64> = e
        .stores
        .iter()
        .filter_map(|s| match s.value {
            Value::Constant(v) => Some(v),
            _ => None,
        })
        .collect();
    assert_eq!(vec![0xffff_ffff, 7], constants, "{:?}", e.stores);
    let stored = e
        .stores
        .iter()
        .find(|s| s.global == kept)
        .expect("the size stored");
    assert_eq!(Value::Unknown, stored.value);
    // exit is called with ud2 after it; the string loaded thrice.
    let exit = e
        .calls
        .iter()
        .find(|c| to(&c.jump, "exit"))
        .expect("exit called");
    assert!(exit.noreturn);
    assert_eq!(Value::Constant(1), exit.args[0]);
    assert_eq!(
        3,
        e.strings
            .iter()
            .filter(|(_, _, t)| t == "/dev/tiny%d")
            .count()
    );
}

/// A line of the C at `addresses`, of constants spelled `texts`.
fn constants(addresses: Vec<u64>, texts: &[String]) -> atlas_decomp::c::CLine {
    use atlas_decomp::c::{CLine, CToken};
    use atlas_decomp::decomp::TokenKind;
    CLine {
        tokens: texts
            .iter()
            .map(|t| CToken {
                kind: TokenKind::Constant,
                text: t.clone(),
                said: None,
                local: None,
                temporary: false,
                global: None,
                person: false,
                value: None,
                address: None,
                field: None,
                passed: None,
                reading: None,
                display: None,
            })
            .collect(),
        calls: Vec::new(),
        addresses,
    }
}

/// ATL-48: a constant whose line's instructions take the address it prints is the global there
/// (pthread_once's once word, in bss) or the function that starts there (tiny_device_init, passed
/// by a `lea`), the function a call of the line passed by that address. The controls: the same
/// once word on a line of no instruction, tiny_device_size's address on pthread_once's line (a
/// datum its instructions do not take), and the string snprintf is given on its own line (taken,
/// but read-only, no datum) stay constants.
#[test]
fn an_address_a_line_takes_is_the_global_or_the_function_there() {
    use atlas_decomp::addresses::{self, Taken};
    use atlas_decomp::c::{Pseudo, Said};
    let image = image();
    let destination = |a| atlas_image::ghidra_image::destination(&image, u64::MAX, a);
    let size = image
        .export_address(&nid("sceTinyDeviceSize"))
        .expect("exported");
    let e = effects::of(&image, size).expect("its effects");
    let once = e
        .calls
        .iter()
        .find(|c| to(&c.jump, "pthread_once"))
        .expect("pthread_once called");
    let (Value::Address(word), Value::Address(init)) = (once.args[0].clone(), once.args[1].clone())
    else {
        panic!("{:?}", once.args)
    };
    let Value::Global { at: kept, .. } = e.returns[0].value else {
        panic!("{:?}", e.returns)
    };
    assert_eq!(
        Some(Taken::Datum),
        addresses::what(&image, word, &destination)
    );
    let ie = effects::of(&image, init).expect("tiny_device_init's effects");
    let snprintf = ie
        .calls
        .iter()
        .find(|c| to(&c.jump, "snprintf"))
        .expect("snprintf called");
    let Value::String { at: path, .. } = snprintf.args[2] else {
        panic!("{:?}", snprintf.args)
    };
    let hex = |v: u64| format!("{v:#x}");
    let mut p = Pseudo {
        name: "sceTinyDeviceSize".into(),
        address: size,
        said: Said::Guess("a test's".into()),
        lines: vec![
            constants(vec![once.at], &[hex(word), hex(init), hex(kept)]),
            constants(Vec::new(), &[hex(word)]),
        ],
        warnings: Vec::new(),
        annotations: Vec::new(),
        values: Vec::new(),
        folds: Vec::new(),
    };
    addresses::mark(
        &mut p,
        &image,
        &e,
        &atlas_decomp::ghidra_facts::Facts::default(),
        destination,
    );
    let l = &p.lines[0];
    assert_eq!(Some(word), l.tokens[0].global);
    assert_eq!(Some(init), l.tokens[1].passed);
    let call = l.call_of(&l.tokens[1]).expect("its call");
    assert!(
        matches!(l.calls[call].jump, Some(atlas_image::image::Jump::Function { address, .. }) if address == init),
        "{:?}",
        l.calls[call]
    );
    // The controls.
    assert_eq!((None, None), (l.tokens[2].global, l.tokens[2].passed));
    assert_eq!(None, p.lines[1].tokens[0].global);
    let mut q = Pseudo {
        address: init,
        lines: vec![constants(vec![snprintf.at], &[hex(path)])],
        ..p.clone()
    };
    addresses::mark(
        &mut q,
        &image,
        &ie,
        &atlas_decomp::ghidra_facts::Facts::default(),
        destination,
    );
    assert!(ie.taken.iter().any(|(_, a)| *a == path));
    let t = &q.lines[0].tokens[0];
    assert_eq!((None, None), (t.global, t.passed));
}

/// ATL-84: what a function's `lea`s point at is read for a string from at most a string's bytes,
/// never the rest of its segment: a title's eboot.bin of tens of megabytes made a caller's summary,
/// which reads every function of its image, take minutes (3 min for CUSA05952's), every query
/// asked after it waiting, a Follow among them. sceTinyLarge takes 64 addresses in a 32 MiB array.
/// The control: reading the segment's rest at each of those addresses, as it was read, takes many
/// times longer than the function's whole effects.
#[test]
fn a_string_is_read_from_its_own_bytes_not_the_rest_of_its_segment() {
    let dir = std::env::temp_dir().join(format!("atlas-decomp-large-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let module = atlas_testkit::sce::build_exporting(
        &dir,
        &[
            "-DTINY_LARGE_DATA",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &["sceTinyLarge"],
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(module).expect("tiny.oelf");
    let _ = std::fs::remove_dir_all(&dir);
    let image = Image::read(raw).expect("tiny's image");
    let large = image
        .export_address(&nid("sceTinyLarge"))
        .expect("exported");
    let started = std::time::Instant::now();
    let e = effects::of(&image, large).expect("its effects");
    let effects = started.elapsed();
    assert!(e.taken.len() >= 64, "{} addresses taken", e.taken.len());
    assert!(e.strings.is_empty(), "zeros are no string: {:?}", e.strings);
    // The control: each address's segment rest, read as it was.
    let started = std::time::Instant::now();
    let copied: usize = e
        .taken
        .iter()
        .map(|(_, a)| image.bytes_from(*a).map_or(0, |b| b.len()))
        .sum();
    let rest = started.elapsed();
    assert!(copied >= 64 << 20, "{copied} bytes");
    assert!(
        effects * 4 < rest,
        "effects {effects:?}, the segments' rests {rest:?}"
    );
}
