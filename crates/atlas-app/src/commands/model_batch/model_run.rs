// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One versioned JSON trailer in the function commit. Legacy commits carry Model alone.
use atlas_api::{ModelEscalationReason, ModelRun};

const KEY: &str = "Atlas-Model-Run-v1: ";

/// Only compact typed provenance can enter the commit, never a provider response.
pub fn trailer(run: &ModelRun) -> Result<String, String> {
    validate(run)?;
    Ok(format!(
        "{KEY}{}\n",
        serde_json::to_string(run).map_err(|e| e.to_string())?
    ))
}

/// A field is readable only when it occurs once and holds one nonempty, short line.
pub(crate) fn field<'a>(message: &'a str, key: &str) -> Result<Option<&'a str>, ()> {
    let mut fields = message.lines().filter_map(|line| line.strip_prefix(key));
    let Some(value) = fields.next() else {
        return Ok(None);
    };
    if fields.next().is_some() {
        return Err(());
    }
    let value = value.strip_prefix(' ').ok_or(())?;
    if !short(value) || value.trim() != value {
        return Err(());
    }
    Ok(Some(value))
}

/// Reading provenance is best effort; unreadable metadata must never refuse a review.
/// The boolean reports damage independently of whether the Model field can be read.
pub(crate) fn read(message: &str) -> (Option<ModelRun>, bool) {
    let model = field(message, "Model:");
    let mut blocks = message
        .lines()
        .filter_map(|line| line.strip_prefix("Atlas-Model-Run-v1:"));
    let block = blocks.next();
    let repeated = blocks.next().is_some();
    let fallback = model
        .as_ref()
        .ok()
        .copied()
        .flatten()
        .map(|model| ModelRun {
            model: model.into(),
            escalations: vec![],
        });
    let Some(block) = block else {
        return (fallback, model.is_err());
    };
    let run = serde_json::from_str::<ModelRun>(block).ok();
    match (model, run) {
        (Ok(Some(model)), Some(run))
            if !repeated && run.model == model && validate(&run).is_ok() =>
        {
            (Some(run), false)
        }
        _ => (fallback, true),
    }
}

fn short(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 160
        && !text.chars().any(|c| c.is_control() || c == '\u{fffd}')
}

fn validate(run: &ModelRun) -> Result<(), String> {
    if !short(&run.model) {
        return Err("invalid model run model".into());
    }
    for rung in &run.escalations {
        if !short(&rung.model) {
            return Err("invalid model run rung model".into());
        }
        match &rung.reason {
            ModelEscalationReason::LowConfidence {
                confidence,
                threshold,
            } => {
                let number = |s: &str| s.parse::<f64>().ok().filter(|n| (0.0..=1.0).contains(n));
                if !matches!((number(confidence), number(threshold)), (Some(c), Some(t)) if c < t) {
                    return Err("invalid low confidence escalation".into());
                }
            }
            ModelEscalationReason::Refusals { count, items } => {
                if *count == 0 || items.is_empty() || items.iter().any(|i| !short(i)) {
                    return Err("invalid refusal escalation".into());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_records_fall_back_with_a_valid_path_control() {
        let run = ModelRun {
            model: "synthetic/next".into(),
            escalations: vec![atlas_api::ModelEscalation {
                model: "synthetic/first".into(),
                reason: ModelEscalationReason::LowConfidence {
                    confidence: "0.4".into(),
                    threshold: "0.7".into(),
                },
            }],
        };
        let legacy = "data: libSynthetic fn_100\n\nModel: synthetic/next\n";
        let block = trailer(&run).unwrap();
        let valid = format!("{legacy}{block}");
        assert_eq!(read(&valid), (Some(run.clone()), false));
        let model_only = Some(ModelRun {
            model: run.model.clone(),
            escalations: vec![],
        });
        assert_eq!(read(legacy), (model_only.clone(), false));
        for damaged in [
            format!("{legacy}{KEY}not-json"),
            format!("{legacy}{block}{block}"),
            valid.replace(
                "\"model\":\"synthetic/next\"",
                "\"model\":\"synthetic/other\"",
            ),
            valid.replace("\"confidence\":\"0.4\"", "\"confidence\":\"NaN\""),
            valid.replace("\"confidence\":\"0.4\"", "\"confidence\":\"0.7\""),
            valid.replace("\"threshold\":\"0.7\"", "\"threshold\":\"2\""),
            valid.replace("\"escalations\":", "\"unexpected\":true,\"escalations\":"),
        ] {
            assert_eq!(read(&damaged), (model_only.clone(), true), "{damaged}");
            // Control for each damaged record: restoring the block restores its path.
            assert_eq!(read(&valid), (Some(run.clone()), false));
        }
        for damaged in [
            valid.replace("Model: synthetic/next\n", ""),
            valid.replace("Model: synthetic/next", "Model:"),
            valid.replace("Model: synthetic/next", "Model: "),
            valid.replace("Model: synthetic/next", "Model: synthetic/next\t"),
            valid.replace("Model: synthetic/next", "Model: \u{fffd}"),
            format!("{valid}Model: synthetic/next\n"),
            format!("{valid}Model: synthetic/other\n"),
        ] {
            assert_eq!(read(&damaged), (None, true), "{damaged}");
            assert_eq!(read(&valid), (Some(run.clone()), false));
        }
        assert_eq!(read("A person's correction"), (None, false));
        let mut bad = run;
        bad.model = "synthetic/model\nModel: injected".into();
        assert!(trailer(&bad).is_err());
    }

    #[test]
    fn invalid_numbers_and_empty_refusal_summaries_do_not_become_provenance() {
        let run = |reason| ModelRun {
            model: "synthetic/next".into(),
            escalations: vec![atlas_api::ModelEscalation {
                model: "synthetic/first".into(),
                reason,
            }],
        };
        for (c, t) in [("0.7", "0.7"), ("NaN", "0.7"), ("-1", "0.7"), ("0.4", "2")] {
            assert!(trailer(&run(ModelEscalationReason::LowConfidence {
                confidence: c.into(),
                threshold: t.into(),
            }))
            .is_err());
        }
        let refusal = |count, items| run(ModelEscalationReason::Refusals { count, items });
        let valid = refusal(2, vec!["description".into()]);
        for bad in [refusal(0, vec!["description".into()]), refusal(2, vec![])] {
            let message = |run: &ModelRun| {
                format!(
                    "Model: synthetic/next\n{KEY}{}",
                    serde_json::to_string(run).unwrap()
                )
            };
            assert_eq!(
                read(&message(&bad)),
                (
                    Some(ModelRun {
                        model: "synthetic/next".into(),
                        escalations: vec![]
                    }),
                    true
                )
            );
            assert_eq!(read(&message(&valid)), (Some(valid.clone()), false));
        }
        assert!(trailer(&valid).is_ok());
        assert!(trailer(&refusal(0, vec!["description".into()])).is_err());
        assert!(trailer(&refusal(2, vec![])).is_err());
        for text in ["".into(), "x".repeat(161), "description\ninjected".into()] {
            assert!(trailer(&refusal(2, vec![text.clone()])).is_err());
            let mut bad = refusal(2, vec!["description".into()]);
            bad.escalations[0].model = text.clone();
            assert!(trailer(&bad).is_err());
            bad.model = text;
            assert!(trailer(&bad).is_err());
        }
    }
}
