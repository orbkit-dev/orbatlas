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
