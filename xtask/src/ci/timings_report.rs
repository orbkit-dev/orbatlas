use std::fs;
use std::io::Write;
use std::path::Path;

/// Aggregate the phase records in one JSON artifact and the same facts in the job summary.
pub fn summary(dir: &Path, destination: &Path, summary: Option<&Path>) -> Result<(), String> {
    let mut phases = Vec::new();
    let mut cache = serde_json::Value::Null;
    if dir.exists() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|e| e == "json") {
                let value: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                if path.file_name().unwrap() == "cache.json" {
                    cache = value;
                } else {
                    phases.push(value);
                }
            }
        }
    }
    phases.sort_by_key(|v| v["start_ms"].as_u64().unwrap_or_default());
    let mut text = String::from("CI phase timings (milliseconds)\n\n| Phase | Start (Unix ms) | End (Unix ms) | Duration ms | Status |\n| --- | ---: | ---: | ---: | --- |\n");
    for phase in &phases {
        text.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            phase["phase"].as_str().unwrap_or("unknown"),
            phase["start_ms"],
            phase["end_ms"],
            phase["duration_ms"],
            phase["status"].as_str().unwrap_or("unknown")
        ));
    }
    text.push_str(&format!(
        "\nCache matched key: {}; provenance: {}\n",
        cache["matched_key"], cache["provenance"]
    ));
    println!("{text}");
    fs::write(
        destination,
        serde_json::to_vec_pretty(&serde_json::json!({"version":1,"phases":phases,"cache":cache}))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if let Some(path) = summary {
        writeln!(
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| e.to_string())?,
            "{text}"
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
