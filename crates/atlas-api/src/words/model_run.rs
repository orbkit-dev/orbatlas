//! Committed model provenance, shared by every front end.
use crate::{ModelEscalationReason, ModelRun};

pub fn review_model_run(function: &crate::ReviewFunction) -> Vec<String> {
    let mut lines = function
        .model_run
        .as_ref()
        .map(model_run)
        .unwrap_or_default();
    if function.model_run_unreadable {
        // Never show a partial path as if it were the complete record.
        lines.truncate(1);
        if lines.is_empty() {
            lines.push("Choosing model unknown".into());
        }
        lines.push("Model record could not be read".into());
    }
    lines
}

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

    #[test]
    fn unreadable_record_is_visible_with_known_and_unknown_model_controls() {
        let mut function = crate::ReviewFunction {
            id: crate::ReviewFunctionId {
                platform: "ps4".into(),
                firmware: "11.00".into(),
                function: crate::FunctionId::base("libSynthetic", "fn_100"),
            },
            name: "synthetic".into(),
            head: "synthetic-head".into(),
            changes: vec![],
            mark: crate::ReviewMark::Unread,
            history: vec![],
            model_run: Some(ModelRun {
                model: "synthetic/last".into(),
                escalations: vec![],
            }),
            model_run_unreadable: true,
            summary: Default::default(),
            open_items: None,
            open_items_pending: false,
        };
        assert_eq!(
            review_model_run(&function),
            ["Chosen by synthetic/last", "Model record could not be read"]
        );
        function.model_run = None;
        assert_eq!(
            review_model_run(&function),
            ["Choosing model unknown", "Model record could not be read"]
        );
        // Controls: absence of provenance is ordinary for a person's commit; a readable
        // legacy model has no warning. The path's rendering has its own control above.
        function.model_run_unreadable = false;
        assert!(review_model_run(&function).is_empty());
        function.model_run = Some(ModelRun {
            model: "synthetic/last".into(),
            escalations: vec![],
        });
        assert_eq!(review_model_run(&function), ["Chosen by synthetic/last"]);
    }
}
