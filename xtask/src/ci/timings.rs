//! Phase measurements shared with the std-only pre-Cargo helper. No setup decisions live here.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime};

fn now() -> Result<u128, String> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .map_err(|e| e.to_string())
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn directory() -> Option<PathBuf> {
    std::env::var_os("ATLAS_CI_TIMINGS_DIR").map(PathBuf::from)
}

fn name_valid(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err("phase name requires letters, digits or hyphens".into());
    }
    Ok(())
}

pub fn cache(key: &str, verdict: &str) -> Result<(), String> {
    cache_record(directory().as_deref(), key, verdict)
}

fn cache_record(directory: Option<&Path>, key: &str, verdict: &str) -> Result<(), String> {
    if let Some(dir) = directory {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        fs::write(
            dir.join("cache.json"),
            format!(
                "{{\"matched_key\":{},\"provenance\":{}}}",
                quoted(key),
                quoted(verdict)
            ),
        )
        .map_err(|e| e.to_string())?;
    }
    println!("CI cache: matched_key={key:?}; provenance={verdict}");
    Ok(())
}

fn start(dir: &Path, name: &str) -> Result<u128, String> {
    name_valid(name)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let started = now()?;
    fs::write(dir.join(format!("{name}.start")), started.to_string()).map_err(|e| e.to_string())?;
    println!("CI phase {name}: start {started} ms since Unix epoch");
    Ok(started)
}

fn finish(
    dir: &Path,
    name: &str,
    started: u128,
    duration: u128,
    result: &Result<(), String>,
) -> Result<(), String> {
    let ended = now()?;
    let error = result
        .as_ref()
        .err()
        .map_or_else(|| "null".into(), |e| quoted(e));
    let record = format!("{{\"phase\":{},\"start_ms\":{started},\"end_ms\":{ended},\"duration_ms\":{duration},\"status\":{},\"error\":{error}}}", quoted(name), quoted(if result.is_ok() { "success" } else { "failure" }));
    fs::write(dir.join(format!("{name}.json")), record).map_err(|e| e.to_string())?;
    println!(
        "CI phase {name}: end {ended}; duration {duration} ms; {}",
        if result.is_ok() { "success" } else { "failure" }
    );
    Ok(())
}

fn measure(
    dir: &Path,
    name: &str,
    action: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let started = start(dir, name)?;
    let clock = Instant::now();
    let result = action();
    let recorded = finish(dir, name, started, clock.elapsed().as_millis(), &result);
    // Preserve the phase failure even if writing its measurement also fails.
    result.and(recorded)
}

fn command_phase(dir: &Path, name: &str, program: &str, args: &[String]) -> Result<(), String> {
    measure(dir, name, || {
        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{program}: {status}"))
        }
    })
}

pub fn run(args: &[String]) -> Result<(), String> {
    let dir = directory().ok_or("ATLAS_CI_TIMINGS_DIR missing")?;
    match args {
        [verb, key, verdict] if verb == "cache" => cache_record(Some(&dir), key, verdict),
        [verb, name] if verb == "start" => start(&dir, name).map(|_| ()),
        [verb, name, status] if verb == "end" => {
            name_valid(name)?;
            let started: u128 = fs::read_to_string(dir.join(format!("{name}.start")))
                .map_err(|e| e.to_string())?
                .parse::<u128>()
                .map_err(|e| e.to_string())?;
            let result = if status == "success" {
                Ok(())
            } else {
                Err(status.clone())
            };
            finish(&dir, name, started, now()?.saturating_sub(started), &result)
        }
        [verb, name, program, args @ ..] if verb == "phase" => {
            command_phase(&dir, name, program, args)
        }
        _ => Err(
            "usage: timing cache <key> <verdict> | start <phase> | end <phase> <outcome> | phase <phase> <program> [args]"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci::timings_report::summary;
    use atlas_testkit::temp::TempDir;

    #[test]
    fn summary_and_json_keep_success_failure_duration_and_cache_evidence() {
        let f = TempDir::new().unwrap();
        let records = f.join("records");
        measure(&records, "deps", || Ok(())).unwrap();
        // Control: failure propagates while still producing a failed timing record.
        assert_eq!(
            measure(&records, "bootstrap", || Err("synthetic failure".into())),
            Err("synthetic failure".into())
        );
        cache_record(Some(&records), "synthetic-key", "cold: wrong key").unwrap();
        let report = f.join("summary.md");
        fs::write(&report, "earlier summary\n").unwrap();
        summary(&records, &f.join("timings.json"), Some(&report)).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(f.join("timings.json")).unwrap()).unwrap();
        assert_eq!(json["phases"].as_array().unwrap().len(), 2);
        for (name, status, error) in [
            ("deps", "success", serde_json::Value::Null),
            ("bootstrap", "failure", "synthetic failure".into()),
        ] {
            let phase = json["phases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["phase"] == name)
                .unwrap();
            assert_eq!(phase["status"], status);
            assert_eq!(phase["error"], error);
            assert!(phase["duration_ms"].is_u64());
            assert!(phase["end_ms"].as_u64().unwrap() >= phase["start_ms"].as_u64().unwrap());
        }
        assert_eq!(json["cache"]["matched_key"], "synthetic-key");
        let text = fs::read_to_string(&report).unwrap();
        for expected in [
            "earlier summary",
            "deps",
            "bootstrap",
            "failure",
            "synthetic-key",
            "cold: wrong key",
        ] {
            assert!(text.contains(expected));
        }
        // Control: removing a phase removes its row and record; absent evidence is not fabricated.
        fs::remove_file(records.join("bootstrap.json")).unwrap();
        fs::remove_file(records.join("cache.json")).unwrap();
        summary(&records, &f.join("control.json"), None).unwrap();
        let control: serde_json::Value =
            serde_json::from_slice(&fs::read(f.join("control.json")).unwrap()).unwrap();
        assert_eq!(control["phases"].as_array().unwrap().len(), 1);
        assert!(control["cache"].is_null());
    }

    #[test]
    fn command_failure_still_fails_the_step_and_is_recorded() {
        let f = TempDir::new().unwrap();
        command_phase(&f, "success", "sh", &["-c".into(), "exit 0".into()]).unwrap();
        assert!(command_phase(&f, "failure", "sh", &["-c".into(), "exit 9".into()]).is_err());
        for (name, status) in [("success", "success"), ("failure", "failure")] {
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(f.join(format!("{name}.json"))).unwrap()).unwrap();
            assert_eq!(value["status"], status);
        }
        // Control: a command which cannot start is also failed and measured.
        assert!(command_phase(&f, "missing", "/synthetic-missing-program", &[]).is_err());
        assert!(fs::read_to_string(f.join("missing.json"))
            .unwrap()
            .contains("failure"));
    }

    #[test]
    fn json_escaping_roundtrips_control_characters_and_quotes() {
        let text = "synthetic\n\t\"\\\u{1}€";
        assert_eq!(serde_json::from_str::<String>(&quoted(text)).unwrap(), text);
        assert!(serde_json::from_str::<String>(&format!("\"{text}\"")).is_err());
    }
}
