//! Naming policy applies only to identifiers backed by model readings in the trial result.
use super::*;

#[derive(Clone, Copy)]
enum Style {
    Snake,
    Global,
    Structure,
}

impl Style {
    fn rule(self) -> &'static str {
        match self {
            Self::Snake => "snake_case",
            Self::Global => "g_snake_case",
            Self::Structure => "SceXxx PascalCase",
        }
    }

    fn accepts(self, name: &str) -> bool {
        match self {
            Self::Snake => {
                name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                    && name.split('_').all(|word| {
                        !word.is_empty()
                            && word
                                .bytes()
                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                    })
            }
            Self::Global => name
                .strip_prefix("g_")
                .is_some_and(|s| Self::Snake.accepts(s)),
            Self::Structure => name.strip_prefix("Sce").is_some_and(|s| {
                s.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
                    && s.bytes().all(|c| c.is_ascii_alphanumeric())
            }),
        }
    }

    fn suggestion(self, name: &str) -> Option<String> {
        let name = match self {
            Self::Global => name.strip_prefix("g_").unwrap_or(name),
            Self::Structure => name
                .get(..3)
                .filter(|s| s.eq_ignore_ascii_case("sce"))
                .map_or(name, |_| &name[3..]),
            Self::Snake => name,
        };
        let bytes = name.as_bytes();
        let mut snake = String::new();
        for (i, &c) in bytes.iter().enumerate() {
            if c == b'_' {
                if !snake.is_empty() && !snake.ends_with('_') {
                    snake.push('_');
                }
                continue;
            }
            if !c.is_ascii_alphanumeric() {
                return None;
            }
            let boundary = c.is_ascii_uppercase()
                && i > 0
                && (bytes[i - 1].is_ascii_lowercase()
                    || bytes[i - 1].is_ascii_digit()
                    || (bytes[i - 1].is_ascii_uppercase()
                        && bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase)));
            if boundary && !snake.is_empty() && !snake.ends_with('_') {
                snake.push('_');
            }
            snake.push(char::from(c.to_ascii_lowercase()));
        }
        let snake = snake.trim_end_matches('_');
        let suggested = match self {
            Self::Snake => snake.to_string(),
            Self::Global => format!("g_{snake}"),
            Self::Structure => {
                let mut pascal = String::from("Sce");
                for word in snake.split('_').filter(|w| !w.is_empty()) {
                    pascal.push_str(&word[..1].to_ascii_uppercase());
                    pascal.push_str(&word[1..]);
                }
                pascal
            }
        };
        self.accepts(&suggested).then_some(suggested)
    }
}

pub(super) fn check(
    annotations: bool,
    section: &str,
    entry: &Value,
    key: &str,
    issues: &mut Vec<SubmitIssue>,
) {
    let (field, kind, style) = match (annotations, section) {
        (true, "functions") => ("name", "internal function", Style::Snake),
        (true, "locals") => ("name", "local", Style::Snake),
        (true, "globals") => ("name", "global", Style::Global),
        (_, "structures") => (
            if annotations { "name" } else { "structure" },
            "structure",
            Style::Structure,
        ),
        // Public function names are NID-checked; their spelling is never changed here.
        _ => ("", "", Style::Snake),
    };
    if !field.is_empty() {
        identifier(
            entry,
            entry,
            field,
            if section == "structures" {
                "structure"
            } else {
                "name"
            },
            key,
            (kind, style),
            issues,
        );
    }
    if section == "functions" {
        // Public parameters own their sources. An internal prototype cites its parent entry.
        for (index, param) in entry["params"].as_array().into_iter().flatten().enumerate() {
            identifier(
                param,
                if annotations { entry } else { param },
                "name",
                if annotations { "prototype" } else { "name" },
                &format!("{key}:params[{index}]"),
                ("parameter", Style::Snake),
                issues,
            );
        }
    }
}

fn identifier(
    value: &Value,
    provenance: &Value,
    field: &str,
    part: &str,
    key: &str,
    (kind, style): (&str, Style),
    issues: &mut Vec<SubmitIssue>,
) {
    let Some(name) = value[field].as_str().filter(|s| !s.is_empty()) else {
        return;
    };
    if style.accepts(name) {
        return;
    }
    for source in provenance["sources"].as_array().into_iter().flatten() {
        if !source["for"]
            .as_array()
            .is_some_and(|p| p.iter().any(|p| p == part))
        {
            continue;
        }
        let Ok(source @ Source::ModelReading { .. }) = serde_json::from_value(source.clone())
        else {
            continue;
        };
        let suggestion = style
            .suggestion(name)
            .map(|s| format!("; use {s}"))
            .unwrap_or_default();
        issues.push(SubmitIssue {
            item: SubmitItem::Choice {
                key: format!("{key}:{field}"),
            },
            label: format!("{kind} {name}"),
            why: format!("{kind} {name} must use {}{suggestion}", style.rule()),
            source: Some(source),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn model_identifiers_require_each_style_with_person_and_unrelated_source_controls() {
        let source = json!({"kind":"model-reading", "model":"synthetic/model",
            "image":"synthetic.sprx", "at":"0x100", "insn":"ret", "for":["name"]});
        for (annotations, section, field, bad, good, rule) in [
            (
                true,
                "functions",
                "name",
                "padReadPortState",
                "pad_read_port_state",
                "snake_case",
            ),
            (true, "locals", "name", "padSlot", "pad_slot", "snake_case"),
            (
                true,
                "globals",
                "name",
                "g_padFd",
                "g_pad_fd",
                "g_snake_case",
            ),
            (
                true,
                "structures",
                "name",
                "ime_dialog_context",
                "SceImeDialogContext",
                "SceXxx PascalCase",
            ),
            (
                false,
                "structures",
                "structure",
                "ime_dialog_context",
                "SceImeDialogContext",
                "SceXxx PascalCase",
            ),
        ] {
            let mut entry = json!({(field):bad,"sources":[source]});
            entry["sources"][0]["for"] = json!([if section == "structures" {
                "structure"
            } else {
                "name"
            }]);
            let inspect = |entry: &Value| {
                let mut issues = Vec::new();
                check(annotations, section, entry, "synthetic-key", &mut issues);
                issues
            };
            let issues = inspect(&entry);
            assert_eq!(issues.len(), 1, "{section}: {issues:?}");
            assert!(issues[0].why.contains(bad) && issues[0].why.contains(rule));
            assert!(issues[0].why.contains(&format!("use {good}")));
            assert!(matches!(
                issues[0].source,
                Some(Source::ModelReading { .. })
            ));
            assert_eq!(
                issues[0].item,
                SubmitItem::Choice {
                    key: format!("synthetic-key:{field}")
                }
            );
            entry[field] = json!(good);
            assert!(inspect(&entry).is_empty());
            // Same identifier, different chooser: personal spellings are outside the policy.
            entry[field] = json!(bad);
            entry["sources"][0]["kind"] = json!("reading");
            entry["sources"][0].as_object_mut().unwrap().remove("model");
            assert!(inspect(&entry).is_empty());
            // Model evidence for a type must not claim ownership of a person's name.
            entry["sources"] = json!([source]);
            entry["sources"][0]["for"] = json!(["type"]);
            assert!(inspect(&entry).is_empty());
        }
        for annotations in [false, true] {
            let mut entry = json!({"name":"scePublicCamelCase", "sources":[source],
                "params":[{"name":"padHandle","sources":[source]}]});
            entry["sources"][0]["for"] = json!(["prototype"]);
            if !annotations {
                entry["sources"][0]["for"] = json!(["name", "prototype"]);
            }
            let inspect = |entry: &Value| {
                let mut issues = Vec::new();
                check(annotations, "functions", entry, "function", &mut issues);
                issues
            };
            let issues = inspect(&entry);
            assert_eq!(issues.len(), 1, "{issues:?}");
            assert_eq!(issues[0].label, "parameter padHandle");
            assert!(issues[0].why.contains("snake_case; use pad_handle"));
            entry["params"][0]["name"] = json!("pad_handle");
            assert!(inspect(&entry).is_empty());
        }
    }

    #[test]
    fn style_boundaries_and_mechanical_suggestions_have_invalid_controls() {
        for (style, good, bad) in [
            (Style::Snake, "read_port_2", "read__port"),
            (Style::Snake, "fd", "Fd"),
            (Style::Snake, "read_http_state", "readHTTPState"),
            (Style::Global, "g_pad_fd", "pad_fd"),
            (Style::Global, "g_pad_fd", "g__pad_fd"),
            (
                Style::Structure,
                "SceImeDialogContext",
                "SceimeDialogContext",
            ),
            (Style::Structure, "SceUID", "SceIme_Dialog"),
        ] {
            assert!(style.accepts(good), "{good}");
            assert!(!style.accepts(bad), "{bad}");
            if let Some(suggested) = style.suggestion(bad) {
                assert!(style.accepts(&suggested), "{suggested}");
            }
        }
        assert_eq!(
            Style::Snake.suggestion("readHTTPState").as_deref(),
            Some("read_http_state")
        );
        assert_eq!(
            Style::Structure
                .suggestion("sce_ime_dialog_context")
                .as_deref(),
            Some("SceImeDialogContext")
        );
        assert_eq!(Style::Snake.suggestion("12"), None);
        assert_eq!(Style::Snake.suggestion("bad-name"), None);
    }
}
