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

pub(crate) fn read(message: &str) -> Result<Option<ModelRun>, String> {
    let Some(model) = message.lines().find_map(|l| l.strip_prefix("Model: ")) else {
        return Ok(None);
    };
    let mut blocks = message.lines().filter_map(|l| l.strip_prefix(KEY));
    let run = match blocks.next() {
        Some(json) => serde_json::from_str::<ModelRun>(json)
            .map_err(|e| format!("invalid model run trailer: {e}"))?,
        None => ModelRun {
            model: model.into(),
            escalations: vec![],
        },
    };
    if blocks.next().is_some() || run.model != model {
        return Err("model run trailer is repeated or disagrees with Model".into());
    }
    validate(&run)?;
    Ok(Some(run))
}

fn validate(run: &ModelRun) -> Result<(), String> {
    let short = |text: &str| {
        !text.trim().is_empty()
            && text.chars().count() <= 160
            && !text.chars().any(char::is_control)
    };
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
    fn trailer_round_trips_with_missing_mismatched_and_malformed_controls() {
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
        assert_eq!(
            read(&format!("{legacy}{block}")).unwrap(),
            Some(run.clone())
        );
        assert_eq!(read(legacy).unwrap().unwrap().escalations, vec![]);
        assert!(read(&format!("{legacy}{KEY}not-json")).is_err());
        assert!(read(&format!("{legacy}{block}{block}")).is_err());
        assert!(read(&format!("Model: synthetic/other\n{block}")).is_err());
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
        assert!(trailer(&refusal(2, vec!["description".into()])).is_ok());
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
