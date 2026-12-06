//! Committed model provenance, shared by every front end.
use crate::{ModelEscalationReason, ModelRun};

pub fn model_run(run: &ModelRun) -> Vec<String> {
    let mut lines = vec![format!("Chosen by {}", run.model)];
    for rung in &run.escalations {
        let why = match &rung.reason {
            ModelEscalationReason::LowConfidence {
                confidence,
                threshold,
            } => format!("confidence {confidence} below {threshold}"),
            ModelEscalationReason::Refusals { count, items } => format!(
                "{}; last refused items: {}",
                super::count(*count as u64, "refusal", "refusals"),
                items
                    .iter()
                    .map(|item| super::plain(item))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        lines.push(format!("Escalated from {}: {why}", rung.model));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ModelEscalation;

    #[test]
    fn model_and_reasons_use_shared_words_with_no_escalation_control() {
        let mut run = ModelRun {
            model: "synthetic/last".into(),
            escalations: vec![],
        };
        assert_eq!(model_run(&run), ["Chosen by synthetic/last"]);
        run.escalations = vec![
            ModelEscalation {
                model: "synthetic/first".into(),
                reason: ModelEscalationReason::LowConfidence {
                    confidence: "0.4".into(),
                    threshold: "0.7".into(),
                },
            },
            ModelEscalation {
                model: "synthetic/second".into(),
                reason: ModelEscalationReason::Refusals {
                    count: 2,
                    items: vec!["description".into(), "function reading".into()],
                },
            },
        ];
        assert_eq!(model_run(&run), [
            "Chosen by synthetic/last",
            "Escalated from synthetic/first: confidence 0.4 below 0.7",
            "Escalated from synthetic/second: 2 refusals; last refused items: description, function reading",
        ]);
        run.escalations.clear();
        assert_eq!(
            model_run(&run).len(),
            1,
            "removing the path removes every escalation line"
        );
    }
}
