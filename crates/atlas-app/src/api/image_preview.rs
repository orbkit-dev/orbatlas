//! Read-only code previews retain the complete image identity in their route.
use super::*;

const PREFIX: &str = "/.preview/function/";

pub(super) fn url(id: &FunctionId) -> String {
    let json = serde_json::to_vec(id).expect("function identity serializes");
    let key: String = json.iter().map(|b| format!("{b:02x}")).collect();
    format!("{PREFIX}{key}.html")
}

pub(super) fn function(path: &str) -> Result<Option<FunctionId>, Refusal> {
    let Some(key) = path.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    let invalid = || missing("invalid function preview identity");
    let key = key.strip_suffix(".html").ok_or_else(invalid)?;
    if key.len() % 2 != 0 || !key.is_ascii() {
        return Err(invalid());
    }
    let bytes = (0..key.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&key[i..i + 2], 16).map_err(|_| invalid()))
        .collect::<Result<Vec<_>, _>>()?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| invalid())
}

pub(super) fn page(path: &str, c: &FunctionC, reading: &atlas_api::Reading) -> PreviewFile {
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    };
    let code = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    let items = reading
        .items
        .iter()
        .map(|item| {
            format!(
                "<li>{}: {} {}</li>",
                escape(&atlas_api::words::reading_label(item)),
                escape(
                    atlas_api::words::reading_needs(item)
                        .as_deref()
                        .unwrap_or_default()
                ),
                escape(
                    atlas_api::words::reading_reason(item)
                        .as_deref()
                        .unwrap_or_default()
                )
            )
        })
        .collect::<String>();
    let body = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{}</title>\
        <h1>{}</h1><p>{} · {:#x}</p><pre>{}</pre><ul>{items}</ul></html>",
        escape(&c.name),
        escape(&c.name),
        escape(&reading.image),
        c.address,
        escape(&code)
    );
    PreviewFile {
        path: path.into(),
        content_type: "text/html; charset=utf-8".into(),
        body: body.into_bytes(),
    }
}
