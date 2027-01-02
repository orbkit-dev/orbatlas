// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A run on a PS5 (atl-107.120): it lies in `hardware/ps5/`, says its platform and its stamp, is held
//! to the exports that `measured/ps5/` has, and lands in `measured/ps5/hardware/`. Nothing of one
//! platform's runs reaches the other's files. The run is atlas-testkit's synthetic one, said to be of
//! a PS5, and the library is written here: every value is invented.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_format::firmware::{Root, ROWS};
use atlas_format::validate::hardware::{validate, validate_at, validate_file};
use atlas_measure::hardware;
use serde_json::{json, Value};

/// The synthetic run, which a PS4's stamp is on.
const RUN: &str = "2026-01-11-synth-b";
/// The same said to be of a PS5.
const PS5_RUN: &str = "2026-02-03-synth-ps5";
const PS4_STAMP: &str = "firmware 11.008.001 (0x11008001)";
const PS5_STAMP: &str = "firmware 13.590.001 (0x13590001)";

const PS4: Root = Root {
    platform: "ps4",
    firmware: "11.00",
};
const PS5: Root = Root {
    platform: "ps5",
    firmware: "13.60",
};

type Files = BTreeMap<Root, BTreeMap<String, String>>;

/// A project: `hardware/`, `measured/`, and ps4libdoc's synthetic tables.
struct World(atlas_testkit::temp::TempDir);

impl World {
    /// With the PS4 run where `ps4`, and the PS5 run, whose log and record are `edited`.
    fn new(ps4: bool, edited: impl FnOnce(&mut String, &mut Value)) -> World {
        let w = World(atlas_testkit::temp::TempDir::new().expect("fixture directory"));
        let (log, record) = synthetic();
        std::fs::create_dir_all(w.0.join("hardware/ps5")).expect("mkdir");
        if ps4 {
            w.run("hardware", RUN, &log, &record);
        }
        let mut log = untagged(&log);
        let mut record = record;
        record["run"] = json!(PS5_RUN);
        record["log"] = json!(format!("{PS5_RUN}.klog"));
        record["platform"] = json!("ps5");
        record["firmware"] = json!("13.60");
        edited(&mut log, &mut record);
        w.run("hardware/ps5", PS5_RUN, &log, &record);
        // What the four functions are exports of, as this PS5 is measured.
        for t in synthetic().1["targets"]
            .as_object()
            .expect("targets")
            .values()
        {
            let library = t["library"].as_str().expect("a library");
            w.library(library, |doc| {
                let id = atlas_shared::nid(t["function"].as_str().expect("a function"));
                doc["functions"][id] = json!({});
                doc["image"]["source_path"] = t["module"].clone();
            });
        }
        w
    }

    fn run(&self, dir: &str, run: &str, log: &str, record: &Value) {
        let at = self.0.join(dir);
        std::fs::write(at.join(format!("{run}.klog")), log).expect("written");
        std::fs::write(at.join(format!("{run}.json")), record.to_string()).expect("written");
    }

    /// `library`'s PS5 measurement after `edit`, as much of it as a run is held to.
    fn library(&self, library: &str, edit: impl FnOnce(&mut Value)) {
        let dir = self.0.join("measured/ps5").join(library);
        let file = dir.join("core.json");
        let mut doc = std::fs::read_to_string(&file).map_or_else(
            |_| json!({"image": {"platform": "ps5", "firmware": "13.60"}, "functions": {}}),
            |t| serde_json::from_str(&t).expect("JSON"),
        );
        edit(&mut doc);
        std::fs::create_dir_all(dir).expect("mkdir");
        std::fs::write(file, doc.to_string()).expect("written");
    }

    fn given(&self) -> Result<Files, String> {
        hardware::ingest_roots(
            &self.0.join("hardware"),
            &external(),
            &self.0.join("measured"),
            ROWS,
        )
    }
}

/// The synthetic log as a PS5 prints it: its stamp, and no tag before a program's line.
fn untagged(log: &str) -> String {
    log.replace(PS4_STAMP, PS5_STAMP).replace("<118>", "")
}

fn external() -> PathBuf {
    atlas_testkit::synthetic("hardware/ps4libdoc")
}

fn synthetic() -> (String, Value) {
    let at = atlas_testkit::synthetic("hardware/runs").join(RUN);
    let read = |ext: &str| std::fs::read_to_string(at.with_extension(ext)).expect("written");
    let record = serde_json::from_str(&read("json")).expect("JSON");
    (read("klog"), record)
}

fn doc(files: &Files, root: Root, library: &str) -> Value {
    serde_json::from_str(&files[&root][&format!("{library}.json")]).expect("JSON")
}

#[test]
fn a_run_on_a_ps5_lands_in_ps5s_root_and_leaves_ps4s_files_as_they_were() {
    let files = World::new(true, |_, _| {}).given().expect("ingests");
    assert_eq!(files.keys().collect::<Vec<_>>(), [&PS4, &PS5]);

    let kernel = doc(&files, PS5, "libkernel");
    let run = &kernel["runs"][PS5_RUN];
    assert_eq!(run["platform"], "ps5");
    assert_eq!(run["reference_firmware"], "13.60");
    assert_eq!(run["stamp"]["firmware"], "13.590.001");
    assert_eq!(run["record"], format!("hardware/ps5/{PS5_RUN}.json"));
    assert_eq!(kernel["runs"].as_object().map(|r| r.len()), Some(1));
    let key = format!(
        "libkernel:{}:arg1",
        atlas_shared::nid("sceKernelGetAppInfo")
    );
    assert_eq!(kernel["structures"][&key]["size"]["bytes"], 40);
    assert_eq!(kernel["structures"][&key]["from"]["exported"], "13.60");
    for (name, text) in &files[&PS5] {
        let parsed: Value = serde_json::from_str(text).expect("JSON");
        assert_eq!(validate_at(&parsed, "ps5", "13.60"), vec![], "{name}");
    }

    // PS4's files are what its runs give alone, byte for byte, and name no platform.
    let alone = World::new(true, |_, _| {});
    std::fs::remove_dir_all(alone.0.join("hardware/ps5")).expect("removed");
    let alone = alone.given().expect("ingests");
    assert_eq!(alone.keys().collect::<Vec<_>>(), [&PS4]);
    assert_eq!(alone[&PS4], files[&PS4]);
    assert!(files[&PS4].values().all(|t| !t.contains("ps5")));
}

/// Each check of a PS5 run, by what alone is changed. The control is the run unchanged, which
/// [`a_run_on_a_ps5_lands_in_ps5s_root_and_leaves_ps4s_files_as_they_were`] ingests.
#[test]
fn a_run_is_refused_where_its_platform_is_not_what_it_lies_with() {
    type Edit = fn(&mut String, &mut Value);
    let cases: [(&str, Edit, &str); 8] = [
        (
            "no platform said",
            |_, r| {
                r.as_object_mut().expect("a record").remove("platform");
            },
            "says platform: \"ps5\" (decision-29 §6), and this one says nothing",
        ),
        ("another platform", |_, r| r["platform"] = json!("ps4"), "this one says \"ps4\""),
        (
            "a PS4's stamp",
            |l, _| *l = l.replace(PS5_STAMP, PS4_STAMP),
            "the stamp says firmware 11.008.001 (0x11008001), the PS4 row 11.00, and the run is a PS5",
        ),
        (
            "a PS4's firmware",
            |_, r| r["firmware"] = json!("11.00"),
            "the record says firmware 11.00, the PS4 row 11.00, and the run is a PS5 run",
        ),
        (
            "the system software's own number as the stamp",
            |l, _| *l = l.replace(PS5_STAMP, "firmware 13.600.007 (0x13600007)"),
            "nor any other row of the firmware table",
        ),
        (
            "a stamp's value that is not the row's",
            |l, _| *l = l.replace("0x13590001", "0x13590002"),
            "nor any other row of the firmware table",
        ),
        (
            "a firmware no run has stamped",
            |_, r| r["firmware"] = json!("7.00"),
            "ps5 7.00 (no run stamped it)",
        ),
        (
            "no stamp",
            |l, _| {
                let kept = l.lines().filter(|l| !l.contains(" stamp "));
                *l = kept.map(|l| format!("{l}\n")).collect();
            },
            "the log has no stamp with the firmware, and a PS5 run is known by it",
        ),
    ];
    for (what, edit, why) in cases {
        let e = World::new(false, edit).given().expect_err(what);
        assert!(e.contains(why), "{what}: {e}");
    }
    // A PS5 run that lies with PS4's, whether it says what it is or not.
    for (platform, why) in [
        (json!("ps5"), "a run under hardware/ is a PS4 run"),
        (
            json!("ps4"),
            "the record says firmware 13.60, the PS5 row 13.60",
        ),
    ] {
        // What says to be of a PS4 has the log of one, all but the stamp.
        let w = World::new(false, |l, r| {
            if platform == "ps4" {
                *l = synthetic().0.replace(PS4_STAMP, PS5_STAMP);
            }
            r["platform"] = platform;
        });
        for ext in ["json", "klog"] {
            let file = format!("{PS5_RUN}.{ext}");
            std::fs::rename(
                w.0.join("hardware/ps5").join(&file),
                w.0.join("hardware").join(&file),
            )
            .expect("moved");
        }
        let e = w.given().expect_err("a PS5 run among PS4's");
        assert!(e.contains(why), "{e}");
    }
    // One id is one run's.
    let w = World::new(true, |_, _| {});
    let (log, record) = synthetic();
    w.run("hardware/ps5", RUN, &log, &record);
    let e = w.given().expect_err("one id twice");
    assert!(e.contains("a run's id is one run's"), "{e}");
}

/// A PS5 run's functions are held to PS5's measurement: what ps4libdoc lists is PS4's.
#[test]
fn a_ps5_run_is_held_to_the_exports_that_ps5_is_measured_to_have() {
    let id = atlas_shared::nid("sceKernelGetAppInfo");
    type Edit = fn(&mut Value, &str);
    let cases: [(Edit, &str); 4] = [
        (
            |d, id| {
                d["functions"]
                    .as_object_mut()
                    .expect("functions")
                    .remove(id);
            },
            "is not an export of libkernel in /system/common/lib/libkernel.sprx according to \
             measured/ps5/libkernel/",
        ),
        (
            |d, _| d["image"]["firmware"] = json!("7.00"),
            "whose firmware is \"7.00\", and the run's is 13.60",
        ),
        (
            |d, _| d["image"]["platform"] = json!("ps4"),
            "whose platform is \"ps4\", and the run's is ps5",
        ),
        (
            |d, _| d["image"]["source_path"] = json!("/system/common/lib/libOther.sprx"),
            "whose source_path is",
        ),
    ];
    for (edit, why) in cases {
        let w = World::new(false, |_, _| {});
        w.library("libkernel", |d| edit(d, &id));
        let e = w.given().expect_err("refused");
        assert!(e.contains(why), "{e}");
    }
    let w = World::new(false, |_, _| {});
    std::fs::remove_dir_all(w.0.join("measured/ps5/libkernel")).expect("removed");
    let e = w.given().expect_err("unmeasured");
    assert!(
        e.contains("held to the exports that measured/ps5/libkernel/ has"),
        "{e}"
    );
    // The control: a function that ps4libdoc does not list and PS5 has.
    let w = World::new(false, |_, r| {
        r["targets"]["appinfo"]["function"] = json!("sceSynthOnlyOnPs5");
    });
    let e = w.given().expect_err("measured nowhere");
    assert!(e.contains("sceSynthOnlyOnPs5"), "{e}");
    w.library("libkernel", |d| {
        d["functions"][atlas_shared::nid("sceSynthOnlyOnPs5")] = json!({});
    });
    w.given().expect("an export of PS5's own");
}

/// What `sceKernelIsNeoMode` answers names a model of PS4, which a PS5's record need not carry. The
/// control: a PS4's must.
#[test]
fn a_neo_answer_names_no_model_of_a_ps5() {
    let with = |log: &str, stamp: &str| {
        let line = log
            .lines()
            .find(|l| l.contains(stamp))
            .expect("a stamp")
            .to_string();
        let neo = line.replace(
            &line[line.find("firmware").expect("it")..],
            "neo 0x00000000",
        );
        log.replace(&line, &format!("{line}\n{neo}"))
    };
    let w = World::new(false, |l, _| *l = with(l, PS5_STAMP));
    let files = w.given().expect("ingests");
    let run = &doc(&files, PS5, "libkernel")["runs"][PS5_RUN];
    assert_eq!(run["stamp"]["neo"], "0x00000000");
    let (log, record) = synthetic();
    w.run("hardware", RUN, &with(&log, PS4_STAMP), &record);
    let e = w.given().expect_err("a PS4 without its model");
    assert!(e.contains("names console ps4"), "{e}");
}

/// The validator holds a file to the root it lies in: each platform's file is valid in its own, and
/// in no other.
#[test]
fn a_file_in_the_other_platforms_root_is_refused_by_the_validator() {
    let files = World::new(true, |_, _| {}).given().expect("ingests");
    let (ps4, ps5) = (doc(&files, PS4, "libkernel"), doc(&files, PS5, "libkernel"));
    let codes = |doc: &Value, rel: &str| -> Vec<&str> {
        let faults = validate_file(doc, Path::new(rel));
        faults.into_iter().map(|f| f.code).collect()
    };
    let other = "run-of-another-platform";
    assert_eq!(codes(&ps4, "measured/ps4/hardware/libkernel.json"), [""; 0]);
    assert_eq!(codes(&ps5, "measured/ps5/hardware/libkernel.json"), [""; 0]);
    assert!(codes(&ps5, "measured/ps4/hardware/libkernel.json").contains(&other));
    assert!(codes(&ps4, "measured/ps5/hardware/libkernel.json").contains(&other));
    // The same firmware's name does not hide the platform.
    let below = "measured/ps4/firmware/13.60/hardware/libkernel.json";
    assert!(codes(&ps5, below).contains(&other));
    assert!(
        codes(&ps5, "measured/ps5/firmware/7.00/hardware/libkernel.json")
            .contains(&"off-root-firmware")
    );
    // A file that lies nowhere a platform names is PS4's, as it was.
    assert!(validate(&ps4).is_empty());
    assert_eq!(codes(&ps4, "elsewhere/libkernel.json"), [""; 0]);
}

/// A PS5 run's klog is cut from its capture and held to it where it lies, like a PS4's.
#[test]
fn a_ps5_runs_klog_is_cut_from_its_capture_and_held_to_it() {
    let (log, _) = synthetic();
    let log = log.replace(PS4_STAMP, PS5_STAMP);
    let lines = log.lines().count() + 1;
    // The program's own lines: no tag stands before them in a PS5's log, as in the klog cut from it.
    let printed: Vec<&str> = log
        .lines()
        .map(|l| l.split_once("<118>").expect("a tag").1)
        .collect();
    let timed = |before: &str| -> String {
        let timed = printed.iter().map(|l| format!("10:00:00 {before}{l}\n"));
        format!(
            "10:00:00 a line of the console's own\n{}",
            timed.collect::<String>()
        )
    };
    let raw = timed("") + "10:00:01 the end of sce.synth\n";
    let w = World::new(false, |l, r| {
        *l = "not cut yet\n".into();
        r["raw_capture"] = json!({"file": "capture.log", "lines": [1, lines + 1],
                                  "sha256": atlas_shared::sha256(raw.as_bytes())});
    });
    let (hw, captures) = (w.0.join("hardware"), w.0.join("captures"));
    std::fs::create_dir_all(&captures).expect("mkdir");
    std::fs::write(captures.join("capture.log"), &raw).expect("written");
    let e = hardware::verify_raw(&hw, &captures).expect_err("not the cut");
    assert!(
        e.contains(&format!("{PS5_RUN}.klog is not lines 1-{} of", lines + 1)),
        "{e}"
    );
    assert_eq!(hardware::cut_from_raw(&hw, &captures), Ok(1));
    assert_eq!(hardware::verify_raw(&hw, &captures), Ok(1));
    let klog = hw.join(format!("ps5/{PS5_RUN}.klog"));
    let kept = std::fs::read_to_string(&klog).expect("cut");
    assert_eq!(kept.lines().collect::<Vec<_>>(), printed);
    // The numbers are those of the log with its times.
    let cut = w.given().expect("ingests");
    let timed = World::new(false, |_, _| {}).given().expect("ingests");
    for (root, name) in [(PS5, "libkernel"), (PS5, "libSceUserService")] {
        let of = |files: &Files| doc(files, root, name)["structures"].clone();
        assert_eq!(of(&cut), of(&timed), "{name}");
    }
    // A line that the program did not print, and one that the klog lacks, are refused.
    for other in [
        format!("{kept}sce.note  more\n"),
        kept.replacen("sce.", "sce.x", 1),
    ] {
        assert_ne!(other, kept);
        std::fs::write(&klog, other).expect("written");
        assert!(hardware::verify_raw(&hw, &captures).is_err());
    }
    // The control of the tag: a PS4's klog without it is refused.
    let (log, record) = synthetic();
    w.run("hardware", RUN, &log.replace("<118>", ""), &record);
    std::fs::remove_dir_all(w.0.join("hardware/ps5")).expect("removed");
    let e = w.given().expect_err("a PS4's log has the tag");
    assert!(e.contains("not a <118>sce. line"), "{e}");
}

/// On a PS5 the tag `<118>` stands before the lines of other processes, which are private. None of them
/// reaches the klog, whatever it holds, and a klog that has one is refused without its text. The
/// control is the program's own line beside them.
#[test]
fn a_line_of_another_process_stays_out_of_a_ps5s_klog() {
    let others = [
        "10:00:00 FOREIGN <118>sce.note  x",
        "10:00:00 FOREIGN text <118>stamp z",
        "10:00:00 <118>FOREIGN <118>run.x y",
        "10:00:00 <118>sce.note      FOREIGN",
        "10:00:00 <118>synth.note  FOREIGN",
        "10:00:00.000 <118>sce.note  FOREIGN",
    ];
    let raw = format!("{}\n10:00:00 sce.note  own\n", others.join("\n"));
    let own = json!({"platform": "ps5"});
    let marked = json!({"platform": "ps5", "mark": "synth."});
    assert_eq!(hardware::cut(&raw, 1, 7, &own), "sce.note  own\n");
    assert_eq!(hardware::cut(&raw, 1, 7, &marked), "");
    for other in others {
        let klog = format!("sce.note  own\n{other}\n");
        let w = World::new(false, |l, _| {
            l.push_str(other);
            l.push('\n');
        });
        let e = w.given().expect_err(other);
        assert!(e.contains("it has the tag <118>"), "{e}");
        assert!(!e.contains("FOREIGN") && !e.contains("note"), "{e}");
        let e = hardware::parse_of(&own, &klog).expect_err(other);
        assert!(e.starts_with("line 2: it has the tag <118>"), "{e}");
        let e = hardware::parse_of(&marked, &klog.replace("sce.note  own", "synth.note  own"));
        assert!(e.expect_err(other).contains("it has the tag <118>"));
    }
    // The ingest of a log with a mark of its own.
    let w = World::new(false, |l, r| {
        *l = "synth.note  own\n10:00:00 <118>synth.note  FOREIGN\n".into();
        r["mark"] = json!("synth.");
        r["targets"] = json!({});
    });
    let e = w.given().expect_err("another process's line");
    assert!(e.contains("line 2: it has the tag <118>"), "{e}");
    assert!(hardware::parse_of(&own, "sce.note  own\n").is_ok());
    assert!(hardware::parse_of(&marked, "synth.note  own\n").is_ok());
}

/// `--cut-from` writes no klog that the ingest would refuse for what it holds: the record says the
/// platform whose directory it lies in, and the cut parses. Otherwise every klog stays as it was, and
/// the line is told by its number in the capture alone. The control of each is the same capture
/// without the line, or the record with its own platform, which is cut.
#[test]
fn a_klog_that_would_be_refused_is_never_written() {
    const OLD: &str = "the klog that was there\n";
    // The capture's line 2 is another process's, and the run's record says the platform `said`.
    let cut = |dir: &str, said: Option<&str>, mark: Option<&str>, lines: &[&str]| {
        let w = World(atlas_testkit::temp::TempDir::new().expect("fixture directory"));
        let (hw, captures) = (w.0.join("hardware"), w.0.join("captures"));
        for dir in [&hw.join("ps5"), &captures] {
            std::fs::create_dir_all(dir).expect("mkdir");
        }
        let run = |dir: &str, run: &str, raw: &str, said: Option<&str>, mark: Option<&str>| {
            std::fs::write(captures.join(format!("{run}.log")), raw).expect("written");
            let mut record = json!({"run": run, "log": format!("{run}.klog"), "targets": {},
                "raw_capture": {"file": format!("{run}.log"), "lines": [1, raw.lines().count()],
                                "sha256": atlas_shared::sha256(raw.as_bytes())}});
            for (key, value) in [("platform", said), ("mark", mark)] {
                if let Some(value) = value {
                    record[key] = json!(value);
                }
            }
            w.run(dir, run, OLD, &record);
        };
        // A sound run, which comes first and is written only with the other.
        run(
            "hardware",
            "a-sound",
            "10:00:00.000 <118>sce.note  own\n",
            None,
            None,
        );
        run(dir, "b-run", &format!("{}\n", lines.join("\n")), said, mark);
        let got = hardware::cut_from_raw(&hw, &captures);
        let klog = |path: String| std::fs::read_to_string(w.0.join(path)).expect("a klog");
        let klogs = [
            klog("hardware/a-sound.klog".into()),
            klog(format!("{dir}/b-run.klog")),
        ];
        (got, klogs)
    };
    let refused = |got: (Result<usize, String>, [String; 2]), says: &str| {
        let (got, klogs) = got;
        let e = got.expect_err(says);
        assert!(e.contains(says), "{e}");
        assert!(!e.contains("FOREIGN") && !e.contains("note"), "{e}");
        assert_eq!(klogs, [OLD, OLD], "{says}");
    };
    let written = |got: (Result<usize, String>, [String; 2]), klog: &str| {
        let sound = "10:00:00.000 <118>sce.note  own\n";
        assert_eq!(got, (Ok(2), [sound.to_string(), klog.to_string()]));
    };
    let (ps4, ps5) = ("hardware", "hardware/ps5");

    // A PS5's log cut as a PS4's would keep the lines of other processes alone.
    let of_ps5 = [
        "10:00:00 sce.note  own",
        "10:00:00 FOREIGN <118>sce.note  x",
    ];
    for said in [None, Some("ps4")] {
        refused(cut(ps5, said, None, &of_ps5), "says platform: \"ps5\"");
        refused(
            cut(ps5, said, Some("synth."), &of_ps5),
            "says platform: \"ps5\"",
        );
    }
    written(cut(ps5, Some("ps5"), None, &of_ps5), "sce.note  own\n");
    refused(
        cut(ps4, Some("ps5"), None, &of_ps5),
        "under hardware/ is a PS4 run",
    );

    // Lines that a cut takes and the ingest does not read.
    let tagged = [
        "10:00:00.000 <118>sce.note  own",
        "10:00:00.000 <6>FOREIGN",
        "FOREIGN <118>sce.note  x",
    ];
    refused(cut(ps4, None, None, &tagged), "takes line 3,");
    written(
        cut(ps4, None, None, &tagged[..2]),
        "10:00:00.000 <118>sce.note  own\n",
    );
    let marked = [
        "10:00:00 <6>FOREIGN",
        "10:00:00 <118>synth.note  own",
        "10:00:00 FOREIGN <118>synth.note  x",
    ];
    refused(cut(ps4, None, Some("synth."), &marked), "takes line 3,");
    written(
        cut(ps4, None, Some("synth."), &marked[..2]),
        "synth.note  own\n",
    );
    let row = [
        "10:00:00 sce.note  own",
        "10:00:00 FOREIGN",
        "10:00:00 sce.note  0000: 12 FOREIGN",
    ];
    refused(cut(ps5, Some("ps5"), None, &row), "takes line 3,");
    // A mark that is none would take every line that has the tag.
    for mark in ["", "synth"] {
        let all = ["10:00:00 <118>FOREIGN  x"];
        refused(
            cut(ps4, None, Some(mark), &all),
            "mark is a word and a full stop",
        );
    }
}

/// The login list of a PS5's log is masked as a PS4's is. The id is invented.
#[test]
fn a_login_list_without_the_tag_is_masked() {
    let klog = "sce.users     rc 0/0, wrote [0, 8) = 8 bytes of a 16-byte buffer\n\
                sce.users     0000: 12 34 56 78 ff ff ff ff  aa aa aa aa aa aa aa aa\n\
                sce.other     0000: 12 34 56 78\n";
    let tags = std::collections::BTreeSet::from(["users".to_string()]);
    let masked = hardware::mask_user_ids(klog, &tags);
    assert_eq!(masked, klog.replacen("12 34 56 78", "<user>", 1));
    assert_eq!(hardware::mask_user_ids(&masked, &tags), masked);
    assert_eq!(hardware::mask_user_ids(klog, &Default::default()), klog);
}
