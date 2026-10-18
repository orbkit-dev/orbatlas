// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-88 stage 1 (K1b): the summary as its three files, kernel-interfaces.json and the two CSVs
//! (RFC 4180, a header first), over a hand-written summary of invented NIDs, names and numbers,
//! each check with its control.

use std::collections::BTreeMap;

use atlas_generate::kernel_summary::{
    render_ioctls_csv, render_json, render_syscalls_csv, summary, Summary,
};
use serde_json::json;

const A: &str = "AAAAAAAAAAA";
const B: &str = "BBBBBBBBBBB";

/// The plan's worked example, `name` for A, `extra` another function reaching 54.
fn example(name: &str, extra: bool) -> Summary {
    let mut kernel = json!({B: {"syscall_stub": {"nr": 54}}});
    if extra {
        kernel["CCCCCCCCCCC"] = json!({"syscalls": [{"nr": 54}]});
    }
    let files = [
        (
            "libSceTiny".to_string(),
            json!({"functions": {A: {"syscalls": [{"nr": 54}], "stub_calls": {"calls": [{"nr": 54}]},
                   "ioctl_fields": {"fields": [{"position": 1, "offset": 0, "bits": 32,
                                                "command": "0xc0084401"}]}}}}),
        ),
        ("libkernel".to_string(), json!({ "functions": kernel })),
    ];
    let names = BTreeMap::from([(A.to_string(), name.to_string())]);
    summary("ps5", "7.00", &files, &[], &names)
}

const JSON: &str = r#"{
  "schema": "orbatlas-kernel-summary/2",
  "platform": "ps5",
  "firmware": "7.00",
  "libraries": [
    "libSceTiny",
    "libkernel"
  ],
  "syscalls": [
    {
      "nr": 54,
      "reached_by": [
        {
          "library": "libSceTiny",
          "nid": "AAAAAAAAAAA",
          "name": "sceTinyIoctl",
          "how": [
            "run",
            "stub_call"
          ]
        },
        {
          "library": "libkernel",
          "nid": "BBBBBBBBBBB",
          "how": [
            "stub"
          ]
        }
      ]
    }
  ],
  "ioctls": [
    {
      "command": "0xc0084401",
      "direction": "in_out",
      "size": 8,
      "group": "0x44",
      "group_char": "D",
      "number": 1,
      "uses": [
        {
          "library": "libSceTiny",
          "nid": "AAAAAAAAAAA",
          "name": "sceTinyIoctl",
          "position": 1,
          "offset": 0,
          "bits": 32
        }
      ]
    }
  ]
}
"#;

#[test]
fn the_json_is_the_summary_with_two_space_indent_and_a_newline() {
    assert_eq!(render_json(&example("sceTinyIoctl", false)), JSON);
    // Control: a changed field changes the text.
    assert_ne!(render_json(&example("sceTinyOther", false)), JSON);
}

#[test]
fn the_syscall_csv_has_one_row_per_number_and_function() {
    let want = "platform,firmware,nr,library,nid,name,how\n\
                ps5,7.00,54,libSceTiny,AAAAAAAAAAA,sceTinyIoctl,run;stub_call\n\
                ps5,7.00,54,libkernel,BBBBBBBBBBB,,stub\n";
    assert_eq!(render_syscalls_csv(&example("sceTinyIoctl", false)), want);
    // Control: a second function reaching the number adds one row.
    let more = render_syscalls_csv(&example("sceTinyIoctl", true));
    assert_eq!(more.lines().count(), want.lines().count() + 1);
    assert!(
        more.contains("ps5,7.00,54,libkernel,CCCCCCCCCCC,,run\n"),
        "{more}"
    );
}

#[test]
fn a_field_with_a_comma_or_quote_is_quoted() {
    let csv = render_syscalls_csv(&example("a,b", false));
    assert!(csv.contains(",\"a,b\",run;stub_call\n"), "{csv}");
    let csv = render_syscalls_csv(&example("a\"b", false));
    assert!(csv.contains(",\"a\"\"b\",run;stub_call\n"), "{csv}");
    // Control: a plain field is not quoted.
    let csv = render_syscalls_csv(&example("ab", false));
    assert!(
        csv.contains(",ab,run;stub_call\n") && !csv.contains('"'),
        "{csv}"
    );
}

#[test]
fn the_ioctl_csv_has_one_row_per_use() {
    let want = "platform,firmware,command,direction,size,group,group_char,number,library,nid,name,position,offset,bits\n\
                ps5,7.00,0xc0084401,in_out,8,0x44,D,1,libSceTiny,AAAAAAAAAAA,sceTinyIoctl,1,0,32\n";
    let mut s = example("sceTinyIoctl", false);
    assert_eq!(render_ioctls_csv(&s), want);
    // Control: a command with no uses gives no row.
    s.ioctls[0].uses.clear();
    assert_eq!(
        render_ioctls_csv(&s),
        want.lines().next().unwrap_or("").to_string() + "\n"
    );
}

#[test]
fn rendering_twice_gives_the_same_bytes() {
    let s = example("sceTinyIoctl", true);
    assert_eq!(render_json(&s), render_json(&s));
    assert_eq!(render_syscalls_csv(&s), render_syscalls_csv(&s));
    assert_eq!(render_ioctls_csv(&s), render_ioctls_csv(&s));
    assert_eq!(render_json(&s), render_json(&example("sceTinyIoctl", true)));
}
