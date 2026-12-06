// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The executable refuses overflowing evidence addresses. The image is assembled here from
//! ELF headers and eight synthetic data bytes; no console image or identifier is used.

// Reuse the std-only fixture owner without adding a dependency across the layer fence.
#[path = "../../atlas-testkit/src/temp.rs"]
mod fixture_temp;

use serde_json::json;
use sha2::{Digest, Sha256};

fn data_image() -> Vec<u8> {
    let mut bytes = vec![0u8; 0x211];
    bytes[..8].copy_from_slice(b"\x7fELF\x02\x01\x01\x09");
    bytes[0x10..0x12].copy_from_slice(&0xfe18u16.to_le_bytes());
    bytes[0x12..0x14].copy_from_slice(&62u16.to_le_bytes());
    bytes[0x20..0x28].copy_from_slice(&64u64.to_le_bytes());
    bytes[0x36..0x38].copy_from_slice(&56u16.to_le_bytes());
    bytes[0x38..0x3a].copy_from_slice(&4u16.to_le_bytes());
    for (i, (kind, flags, offset, address, size)) in [
        (2u32, 0u32, 0x140u64, 0u64, 80u64),
        (0x6100_0000, 0, 0x1a0, 0, 1),
        (1, 4, 0x200, 0x1000, 8),
        (1, 5, 0x210, 0x2000, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 64 + i * 56;
        bytes[at..at + 4].copy_from_slice(&kind.to_le_bytes());
        bytes[at + 4..at + 8].copy_from_slice(&flags.to_le_bytes());
        bytes[at + 8..at + 16].copy_from_slice(&offset.to_le_bytes());
        bytes[at + 16..at + 24].copy_from_slice(&address.to_le_bytes());
        bytes[at + 32..at + 40].copy_from_slice(&size.to_le_bytes());
        bytes[at + 40..at + 48].copy_from_slice(&size.to_le_bytes());
    }
    // Empty SCE string and symbol tables, relative to PT_SCE_DYNLIBDATA.
    for (i, (tag, value)) in [
        (0x6100_0035u64, 0u64),
        (0x6100_0037, 1),
        (0x6100_0039, 0),
        (0x6100_003f, 0),
    ]
    .into_iter()
    .enumerate()
    {
        let at = 0x140 + i * 16;
        bytes[at..at + 8].copy_from_slice(&tag.to_le_bytes());
        bytes[at + 8..at + 16].copy_from_slice(&value.to_le_bytes());
    }
    bytes[0x210] = 0xc3; // ret, a synthetic executable segment beside the data.
    bytes
}

#[test]
fn check_refuses_overflowing_person_and_model_addresses_with_a_mapped_data_control() {
    let dir = fixture_temp::TempDir::new().expect("fixture directory");
    let store = dir.join("store");
    let module = store.join("ps4/firmware/test/synthetic.sprx");
    std::fs::create_dir_all(module.parent().unwrap()).unwrap();
    let bytes = data_image();
    std::fs::write(&module, &bytes).unwrap();
    let measured = json!({"schema": "orbatlas/1", "library": "libEvidence",
        "image": {"name": "synthetic.sprx", "source_path": "/synthetic.sprx", "platform": "ps4",
            "firmware": "test", "sha256": format!("{:x}", Sha256::digest(&bytes))}, "functions": {}});
    std::fs::write(dir.join("measured.json"), measured.to_string()).unwrap();
    for model in [false, true] {
        for (at, accepted) in [
            ("0x1000", true),
            ("0xffffffffffffffff", false),
            ("0x1000", true),
            ("0x10000000000000000", false),
            ("0x1000", true),
        ] {
            let mut source =
                json!({"for": ["name"], "kind": "reading", "image": "synthetic.sprx", "at": at});
            if model {
                source["kind"] = json!("model-reading");
                source["model"] = json!("example/model");
                source["insn"] = json!("invented instruction");
            }
            let doc = json!({"schema": "orbatlas-names/1", "library": "libEvidence", "constants": [{
                "set": "TestMode", "kind": "enum", "base": "int32_t", "values": [{
                    "value": 0, "name": "TEST_NONE", "sources": [source]}]}]});
            let text: String = doc
                .as_object()
                .unwrap()
                .iter()
                .map(|(key, value)| format!("{key}: {value}\n"))
                .collect();
            std::fs::write(dir.join("names.yaml"), text).unwrap();
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
                .args([
                    "check",
                    "names.yaml",
                    "measured.json",
                    "--no-corpora",
                    "--no-hardware",
                    "--store",
                ])
                .arg(&store)
                .current_dir(&dir)
                .env_remove("ORBATLAS_STORE")
                .output()
                .unwrap();
            assert_eq!(
                out.status.code(),
                Some(i32::from(!accepted)),
                "model={model}, {at}: {out:?}"
            );
            assert!(
                !String::from_utf8_lossy(&out.stdout).contains("reading-not-verified"),
                "{out:?}"
            );
            if !accepted {
                let err = String::from_utf8_lossy(&out.stderr);
                assert!(err.contains("address-not-"), "{err}");
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
