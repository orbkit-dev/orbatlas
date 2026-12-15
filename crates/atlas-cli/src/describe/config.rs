// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Owner-selected OpenRouter ids; credentials remain exclusively in the environment.
use std::num::{NonZeroU64, NonZeroUsize};
use std::time::Duration;

use serde::Deserialize;

use super::escalation;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    model: String,
    #[serde(default)]
    escalation_models: Vec<String>,
    tool_model: String,
    confidence_threshold: f64,
    #[serde(default = "three")]
    max_refusals: NonZeroUsize,
    #[serde(default = "sixteen")]
    max_tool_calls: NonZeroUsize,
    #[serde(default = "three")]
    escalation_max_refusals: NonZeroUsize,
    #[serde(default = "timeout_seconds")]
    timeout_seconds: NonZeroU64,
}

fn timeout_seconds() -> NonZeroU64 {
    NonZeroU64::new(600).unwrap()
}

fn three() -> NonZeroUsize {
    NonZeroUsize::new(3).unwrap()
}

fn sixteen() -> NonZeroUsize {
    escalation::DEFAULT_MAX_TOOL_CALLS.parse().unwrap()
}

pub(super) struct Ladder {
    pub timeout: Duration,
    pub model: String,
    pub escalation_models: Vec<String>,
    pub tool: Option<escalation::Config>,
    pub confidence_threshold: f64,
    pub max_refusals: NonZeroUsize,
}

impl Ladder {
    pub fn read(p: &crate::args::Parsed) -> Result<Self, String> {
        let file = p
            .value("--describe-config")
            .map(|path| {
                let bytes = std::fs::read(path)
                    .map_err(|e| format!("could not read describe configuration: {e}"))?;
                // Do not echo file contents (or serde diagnostics containing an unexpected key).
                serde_json::from_slice::<File>(&bytes)
                    .map_err(|_| "invalid describe configuration".to_string())
            })
            .transpose()?;
        let count = |flag: &str, default| {
            p.value(flag).map_or(Ok(default), |s| {
                s.parse::<NonZeroUsize>()
                    .map_err(|_| format!("{flag} needs a positive count"))
            })
        };
        let model = p
            .value("--model")
            .map(str::to_owned)
            .or_else(|| file.as_ref().map(|f| f.model.clone()))
            .ok_or("describe needs --model <OpenRouter model id> or --describe-config")?;
        let escalation_models = if p.all("--escalate-through").is_empty() {
            file.as_ref()
                .map(|f| f.escalation_models.clone())
                .unwrap_or_default()
        } else {
            p.all("--escalate-through").to_vec()
        };
        let tool_model = p
            .value("--escalate-with")
            .map(str::to_owned)
            .or_else(|| file.as_ref().map(|f| f.tool_model.clone()));
        if std::iter::once(&model)
            .chain(&escalation_models)
            .chain(tool_model.iter())
            .any(|s| s.trim().is_empty())
        {
            return Err("describe model ids must be nonempty".into());
        }
        if tool_model.is_none()
            && (!escalation_models.is_empty()
                || p.value("--max-tool-calls").is_some()
                || p.value("--escalation-max-refusals").is_some())
        {
            return Err("the escalation ladder requires a final --escalate-with model or configured tool_model".into());
        }
        let confidence_threshold = p.value("--confidence-threshold").map_or_else(
            || Ok(file.as_ref().map_or(0.0, |f| f.confidence_threshold)),
            |s| {
                s.parse::<f64>()
                    .map_err(|_| "--confidence-threshold needs a number in [0,1]".to_string())
            },
        )?;
        if !confidence_threshold.is_finite() || !(0.0..=1.0).contains(&confidence_threshold) {
            return Err("confidence threshold must be in [0,1]".into());
        }
        let seconds = p.value("--timeout-seconds").map_or_else(
            || {
                Ok(file
                    .as_ref()
                    .map_or_else(timeout_seconds, |f| f.timeout_seconds))
            },
            |s| {
                s.parse::<NonZeroU64>()
                    .map_err(|_| "--timeout-seconds needs a positive number of seconds".to_string())
            },
        )?;
        Ok(Self {
            timeout: Duration::from_secs(seconds.get()),
            model,
            escalation_models,
            confidence_threshold,
            max_refusals: count(
                "--max-refusals",
                file.as_ref().map_or_else(three, |f| f.max_refusals),
            )?,
            tool: tool_model
                .map(|model| {
                    Ok::<_, String>(escalation::Config {
                        model,
                        max_tool_calls: count(
                            "--max-tool-calls",
                            file.as_ref().map_or_else(sixteen, |f| f.max_tool_calls),
                        )?,
                        max_refusals: count(
                            "--escalation-max-refusals",
                            file.as_ref()
                                .map_or_else(three, |f| f.escalation_max_refusals),
                        )?,
                        writable: true,
                    })
                })
                .transpose()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use atlas_testkit::temp::TempDir;
    use serde_json::{json, Value};

    use super::*;

    fn parsed(path: &std::path::Path, flags: &[&str]) -> crate::args::Parsed {
        let mut args = vec![
            "invented-library".into(),
            "--describe-config".into(),
            path.display().to_string(),
        ];
        args.extend(flags.iter().map(|s| s.to_string()));
        crate::args::parse(&crate::DESCRIBE, &args).unwrap()
    }

    fn valid() -> Value {
        json!({"model":"invented/default","escalation_models":["invented/second","invented/third"],
            "tool_model":"invented/tools","confidence_threshold":0.7,"max_refusals":2,
            "max_tool_calls":8,"escalation_max_refusals":4})
    }

    #[test]
    fn owner_configuration_and_order_with_explicit_override_control() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("describe.json");
        std::fs::write(&path, valid().to_string()).unwrap();
        let ladder = Ladder::read(&parsed(&path, &[])).unwrap();
        assert_eq!(ladder.model, "invented/default");
        assert_eq!(
            ladder.escalation_models,
            ["invented/second", "invented/third"]
        );
        assert_eq!(ladder.confidence_threshold, 0.7);
        assert_eq!(ladder.max_refusals.get(), 2);
        let tool = ladder.tool.unwrap();
        assert_eq!(tool.model, "invented/tools");
        assert_eq!(tool.max_tool_calls.get(), 8);
        assert_eq!(tool.max_refusals.get(), 4);
        let ladder = Ladder::read(&parsed(
            &path,
            &[
                "--model",
                "override/default",
                "--escalate-through",
                "override/one",
                "--escalate-through",
                "override/two",
                "--escalate-with",
                "override/tools",
                "--confidence-threshold",
                "1",
                "--max-refusals",
                "5",
                "--max-tool-calls",
                "6",
                "--escalation-max-refusals",
                "7",
            ],
        ))
        .unwrap();
        assert_eq!(ladder.model, "override/default");
        assert_eq!(ladder.escalation_models, ["override/one", "override/two"]);
        assert_eq!(ladder.confidence_threshold, 1.0);
        assert_eq!(ladder.max_refusals.get(), 5);
        let tool = ladder.tool.unwrap();
        assert_eq!(tool.model, "override/tools");
        assert_eq!(tool.max_tool_calls.get(), 6);
        assert_eq!(tool.max_refusals.get(), 7);
    }

    #[test]
    fn invalid_configuration_is_refused_with_repaired_control() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("describe.json");
        for (key, value) in [
            ("model", json!(" ")),
            ("escalation_models", json!(["valid", ""])),
            ("tool_model", json!("")),
            ("confidence_threshold", json!(-0.1)),
            ("confidence_threshold", json!(1.1)),
            ("max_refusals", json!(0)),
            ("max_tool_calls", json!(0)),
            ("escalation_max_refusals", json!(0)),
            ("api_key", json!("invented-secret")),
        ] {
            let mut broken = valid();
            broken[key] = value;
            std::fs::write(&path, broken.to_string()).unwrap();
            let error = Ladder::read(&parsed(&path, &[]))
                .err()
                .expect("broken configuration refused");
            assert!(!error.contains("invented-secret"));
            std::fs::write(&path, valid().to_string()).unwrap();
            assert!(Ladder::read(&parsed(&path, &[])).is_ok());
        }
        for key in ["model", "tool_model", "confidence_threshold"] {
            let mut broken = valid();
            broken.as_object_mut().unwrap().remove(key);
            std::fs::write(&path, broken.to_string()).unwrap();
            assert!(Ladder::read(&parsed(&path, &[])).is_err());
        }
        // Missing optional limits keep the existing three-refusal/sixteen-call defaults.
        let mut defaults = valid();
        for key in ["max_refusals", "max_tool_calls", "escalation_max_refusals"] {
            defaults.as_object_mut().unwrap().remove(key);
        }
        std::fs::write(&path, defaults.to_string()).unwrap();
        let defaults = Ladder::read(&parsed(&path, &[])).unwrap();
        assert_eq!(defaults.max_refusals.get(), 3);
        let tool = defaults.tool.unwrap();
        assert_eq!(tool.max_tool_calls.get(), 16);
        assert_eq!(tool.max_refusals.get(), 3);
    }
}

#[cfg(test)]
mod timeout_tests {
    use super::*;
    use atlas_testkit::temp::TempDir;
    use serde_json::json;

    #[test]
    fn timeout_defaults_file_and_flag_with_invalid_controls() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("describe.json");
        let parse = |extra: &[&str]| {
            let mut args = vec![
                "invented-library".to_string(),
                "--model".into(),
                "synthetic/model".into(),
            ];
            args.extend(extra.iter().map(|s| s.to_string()));
            Ladder::read(&crate::args::parse(&crate::DESCRIBE, &args).unwrap())
        };
        assert_eq!(parse(&[]).unwrap().timeout, Duration::from_secs(600));
        let file = json!({"model":"synthetic/model","tool_model":"synthetic/tools","confidence_threshold":0.7,"timeout_seconds":900});
        std::fs::write(&path, file.to_string()).unwrap();
        let flags = ["--describe-config", path.to_str().unwrap()];
        assert_eq!(parse(&flags).unwrap().timeout, Duration::from_secs(900));
        assert_eq!(
            parse(&[flags[0], flags[1], "--timeout-seconds", "1200"])
                .unwrap()
                .timeout,
            Duration::from_secs(1200)
        );
        for invalid in ["0", "-1", "abc", "1.5"] {
            assert!(parse(&["--timeout-seconds", invalid]).is_err());
        }
        let mut invalid = file;
        invalid["timeout_seconds"] = json!(0);
        std::fs::write(&path, invalid.to_string()).unwrap();
        assert!(parse(&flags).is_err());
        invalid.as_object_mut().unwrap().remove("timeout_seconds");
        std::fs::write(&path, invalid.to_string()).unwrap();
        assert_eq!(parse(&flags).unwrap().timeout, Duration::from_secs(600));
    }
}
