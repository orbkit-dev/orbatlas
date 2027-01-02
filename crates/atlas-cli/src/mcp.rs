// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Newline-delimited JSON-RPC over Atlas. Writing requires an explicit --rw session.

#[path = "mcp/submit.rs"]
mod submit;

#[cfg(test)]
#[path = "../tests/support/image_availability.rs"]
pub(crate) mod image_availability;

use std::collections::HashMap;
use std::io::{self, BufRead, Write};

use atlas_api::{Atlas, Edit, FunctionId, ListQuery, Revision, Source};
use serde_json::{json, Value};

/// The sole model-facing naming text, also carried by describe prefixes.
pub(crate) const MODEL_RULES: &str = include_str!("model-rules.txt");

const VERSION: &str = "2025-11-25";
const MAX_REQUEST: u64 = 1024 * 1024;
const PAGE: usize = 200;

type RpcResult = Result<Value, (i32, String)>;

enum Access<'a> {
    Read(&'a dyn Atlas),
    Write(&'a mut dyn Atlas),
}

impl<'a> std::ops::Deref for Access<'a> {
    type Target = dyn Atlas + 'a;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Read(atlas) => *atlas,
            Self::Write(atlas) => *atlas,
        }
    }
}

fn invalid(why: impl Into<String>) -> (i32, String) {
    (-32602, why.into())
}

fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, (i32, String)> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid(format!("{key} needs a nonempty string")))
}

/// The number under `key`, decimal or `0x` hexadecimal, with a sign or without.
fn signed(args: &Value, key: &str) -> Result<i64, (i32, String)> {
    let text = string(args, key)?;
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", text),
    };
    let signed = |digits: &str| format!("{sign}{digits}");
    let wrong = || invalid(format!("{key} needs a number: 255, 0xff or -1"));
    if digits.starts_with(['+', '-']) {
        return Err(wrong());
    }
    match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(&signed(hex), 16),
        None => signed(digits).parse(),
    }
    .map_err(|_| wrong())
}

fn address(v: &Value, key: &str) -> Result<u64, (i32, String)> {
    let value = string(v, key)?;
    match value.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => value.parse(),
    }
    .map_err(|_| {
        invalid(format!(
            "{key} needs a decimal or 0x hexadecimal u64 string"
        ))
    })
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}})
}

/// The wire owns only in-memory C text, keyed by revision and identity.
pub(crate) struct Server<'a> {
    atlas: Access<'a>,
    initialized: bool,
    ready: bool,
    c: HashMap<(Revision, FunctionId), String>,
    coordinated: bool,
}

impl<'a> Server<'a> {
    pub(crate) fn new(atlas: &'a dyn Atlas) -> Self {
        Self::with_access(Access::Read(atlas))
    }

    fn with_access(atlas: Access<'a>) -> Self {
        Self {
            atlas,
            initialized: false,
            ready: false,
            c: HashMap::new(),
            coordinated: false,
        }
    }

    /// The describe coordinator owns the journalled save and commit. Tool dispatch,
    /// write authority and the submission gate remain the interactive server's.
    pub(crate) fn writing(atlas: &'a mut dyn Atlas, coordinated: bool) -> Self {
        let mut server = Self::with_access(Access::Write(atlas));
        server.coordinated = coordinated;
        server
    }

    fn message(&mut self, v: Value) -> Option<Value> {
        let id = v.get("id").cloned();
        if !v.is_object()
            || v["jsonrpc"] != "2.0"
            || !v["method"].is_string()
            || id.as_ref().is_some_and(|id| {
                !(id.is_string() || id.as_i64().is_some() || id.as_u64().is_some())
            })
            || v.get("params").is_some_and(|p| !p.is_object())
        {
            return Some(error(Value::Null, -32600, "Invalid Request"));
        }
        let method = v["method"].as_str().expect("validated method");
        let Some(id) = id else {
            if method == "notifications/initialized" && self.initialized {
                self.ready = true;
            }
            // Notifications (including cancellation) never receive responses.
            return None;
        };
        let result = self.request(method, &v["params"]);
        Some(match result {
            Ok(result) => json!({"jsonrpc":"2.0", "id":id, "result":result}),
            Err((code, message)) => error(id, code, &message),
        })
    }

    fn request(&mut self, method: &str, p: &Value) -> RpcResult {
        if method == "ping" {
            return Ok(json!({}));
        }
        if method == "initialize" {
            if self.initialized {
                return Err(invalid("Already initialized"));
            }
            let requested = string(p, "protocolVersion")?;
            if !p["capabilities"].is_object()
                || !p["clientInfo"].is_object()
                || string(&p["clientInfo"], "name").is_err()
                || string(&p["clientInfo"], "version").is_err()
            {
                return Err(invalid("initialize needs capabilities and clientInfo"));
            }
            let version = match requested {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => requested,
                _ => VERSION,
            };
            self.initialized = true;
            return Ok(
                json!({"protocolVersion":version, "capabilities":{"tools":{}},
                "serverInfo":{"name":"orbatlas","version":env!("CARGO_PKG_VERSION")},
                "instructions":instructions(crate::mcp::MODEL_RULES)}),
            );
        }
        if !self.ready {
            return Err((
                -32000,
                "Initialize and send notifications/initialized first".into(),
            ));
        }
        match method {
            "tools/list" => {
                if p.get("cursor").is_some() {
                    return Err(invalid("No cursor: all tools are returned together"));
                }
                Ok(json!({"tools":self.tools()}))
            }
            "tools/call" => self.call(p),
            _ => Err((-32601, format!("Unknown method: {method}"))),
        }
    }

    pub(crate) fn call(&mut self, p: &Value) -> RpcResult {
        let name = string(p, "name")?;
        let definitions = self.tools();
        let definition = definitions
            .iter()
            .find(|t| t["name"] == name)
            .ok_or_else(|| invalid(format!("Unknown tool: {name}")))?;
        let empty = json!({});
        let args = p.get("arguments").unwrap_or(&empty);
        let object = args
            .as_object()
            .ok_or_else(|| invalid("arguments needs an object"))?;
        if name == "submit_function" {
            return self.submit(args);
        }
        let properties = &definition["inputSchema"]["properties"];
        for (key, value) in object {
            let schema = &properties[key];
            if schema.is_null() {
                return Err(invalid(format!("Unknown argument: {key}")));
            }
            if schema["type"] == "string" {
                string(args, key)?;
            } else if schema["type"] == "boolean" {
                if !value.is_boolean() {
                    return Err(invalid(format!("{key} needs a boolean")));
                }
            } else if key == "functions" {
                let functions: Vec<FunctionId> = serde_json::from_value(value.clone())
                    .map_err(|_| invalid("functions needs an array of function identities"))?;
                for function in value.as_array().expect("validated identity array") {
                    let function = function
                        .as_object()
                        .ok_or_else(|| invalid("function identity needs an object"))?;
                    for (field, value) in function {
                        if !["library", "function", "image"].contains(&field.as_str())
                            || value.as_str().is_none_or(str::is_empty)
                        {
                            return Err(invalid("function identities take library, function and optional image strings"));
                        }
                    }
                }
                if functions.is_empty()
                    || functions.iter().any(|f| {
                        f.library.is_empty()
                            || f.function.is_empty()
                            || f.image.as_ref().is_some_and(String::is_empty)
                    })
                {
                    return Err(invalid("functions needs nonempty function identities"));
                }
            } else if schema["type"] == "array" {
                if value.as_array().is_none_or(|a| {
                    a.is_empty() || a.iter().any(|v| v.as_str().is_none_or(|s| s.is_empty()))
                }) {
                    return Err(invalid(format!(
                        "{key} needs a nonempty array of nonempty library strings"
                    )));
                }
            } else if value.as_u64().is_none() {
                return Err(invalid(format!("{key} needs a positive integer")));
            }
        }
        let selection = if name == "next_function" {
            let selectors: Vec<_> = ["library", "libraries", "set", "functions"]
                .into_iter()
                .filter(|key| args.get(key).is_some())
                .collect();
            if selectors.len() != 1 {
                return Err(invalid(
                    "give exactly one of library, libraries, set or functions",
                ));
            }
            Some(match selectors[0] {
                "library" => {
                    atlas_api::NextFunctionSelection::Libraries(vec![
                        string(args, "library")?.into()
                    ])
                }
                "libraries" => atlas_api::NextFunctionSelection::Libraries(
                    serde_json::from_value(args["libraries"].clone()).expect("validated libraries"),
                ),
                "set" => atlas_api::NextFunctionSelection::Set(string(args, "set")?.into()),
                "functions" => atlas_api::NextFunctionSelection::Functions(
                    serde_json::from_value(args["functions"].clone()).expect("validated functions"),
                ),
                _ => unreachable!(),
            })
        } else {
            None
        };
        let library = if name == "next_function" {
            ""
        } else {
            string(args, "library")?
        };
        let start = number(args, "start_line", 1)?;
        let end = number(args, "end_line", start.saturating_add(PAGE - 1))?;
        if end < start || end - start >= PAGE {
            return Err(invalid("Use an inclusive range of at most 200 lines"));
        }
        let at = self.atlas.revision();
        let function = || -> Result<FunctionId, (i32, String)> {
            Ok(FunctionId {
                library: library.into(),
                function: string(args, "function")?.into(),
                image: args
                    .get("image")
                    .map(|_| string(args, "image").map(str::to_string))
                    .transpose()?,
            })
        };
        // Validate identities before calling the backend. Backend refusals are tool errors;
        // malformed arguments and unknown tools are JSON-RPC errors.
        let text: Result<String, String> = match name {
            "next_function" => self
                .atlas
                .next_function_selected(at, selection.as_ref().expect("queue selection"), &[])
                .map(next_text)
                .map_err(|e| e.to_string()),
            "list_functions" => {
                let mut q = ListQuery::of(library);
                q.search = args["query"].as_str().unwrap_or_default().into();
                match args.get("view").and_then(Value::as_str) {
                    None | Some("all") => {}
                    Some("internal") => q.view = atlas_api::ListView::Internal,
                    Some(_) => return Err(invalid("view needs all or internal")),
                }
                self.atlas
                    .function_list(at, &q)
                    .map(|r| pretty(json!(r)))
                    .map_err(|e| e.to_string())
            }
            "function_c" => {
                let f = function()?;
                let key = (at, f.clone());
                if let Some(c) = self.c.get(&key) {
                    Ok(c.clone())
                } else {
                    self.atlas
                        .function_c(at, &f)
                        .and_then(|c| atlas_app::api::code::model_c(&*self.atlas, at, &c))
                        .inspect(|text| {
                            self.c.insert(key, text.clone());
                        })
                        .map_err(|e| e.to_string())
                }
            }
            "function_steps" => {
                let f = function()?;
                self.atlas
                    .steps(at, &f)
                    .map(Some)
                    .or_else(|e| match e {
                        // Internals and exports present in an alternate binary without their
                        // own measurements have reading rows only. Reading validates the full id.
                        atlas_api::Refusal::NotFound { .. }
                            if f.function.starts_with("fn_") || f.image.is_some() =>
                        {
                            Ok(None)
                        }
                        e => Err(e),
                    })
                    .and_then(|steps| {
                        let reading = self.atlas.reading(at, &f)?;
                        let mut value = function_steps_value(steps.as_ref(), &reading);
                        let named = self.error_names(at, &f, steps.as_ref())?;
                        if !named.is_empty() {
                            value["error_names"] = named.into();
                        }
                        Ok(pretty(value))
                    })
                    .map_err(|e| e.to_string())
            }
            "function_asm" => self
                .atlas
                .listing(at, &function()?)
                .map(|listing| {
                    // The code of a library nothing measures says so first, as a comment.
                    let banner = listing.banner.iter().map(|b| format!("; {b}"));
                    banner
                        .chain(listing.lines.iter().map(|l| {
                            l.line
                                .tokens
                                .iter()
                                .map(|t| t.text.as_str())
                                .collect::<String>()
                        }))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .map_err(|e| e.to_string()),
            "assembly_range" => {
                let address = address(args, "address")?;
                let end = args
                    .get("end")
                    .map(|_| self::address(args, "end"))
                    .transpose()?;
                if args.get("count").is_some() && end.is_some() {
                    return Err(invalid("give count or end, not both"));
                }
                let count = args
                    .get("count")
                    .map(|value| {
                        value
                            .as_u64()
                            .filter(|n| *n > 0)
                            .and_then(|n| u32::try_from(n).ok())
                            .ok_or_else(|| invalid("count needs a positive u32 integer"))
                    })
                    .transpose()?;
                self.atlas
                    .assembly_range(
                        at,
                        &atlas_api::AssemblyRange {
                            library: library.into(),
                            image: args["image"].as_str().map(str::to_string),
                            address,
                            count,
                            end,
                        },
                    )
                    .map(|listing| {
                        let mut text = format!("Image: {}\n{}\n", listing.image, listing.note);
                        for line in listing.lines {
                            let owner = line
                                .function_start
                                .map(|start| format!("function {start:#x}"))
                                .unwrap_or_else(|| "outside any function".into());
                            text.push_str(&format!(
                                "{:#x}  {} ; {}\n",
                                line.address, line.instruction, owner
                            ));
                        }
                        text
                    })
                    .map_err(|e| e.to_string())
            }
            "code_pairs" => {
                let other = string(args, "other")?;
                self.atlas
                    .code_pairs(at, &function()?, other)
                    .map(|p| code_pairs_text(&p))
                    .map_err(|e| e.to_string())
            }
            "xrefs" => {
                if args["data"] == true {
                    if args.get("function").is_some() {
                        return Err(invalid(
                            "data xrefs takes address and size, without function",
                        ));
                    }
                    let ask = atlas_api::DataXrefsAsk {
                        library: library.into(),
                        image: args["image"].as_str().map(str::to_string),
                        address: address(args, "address")?,
                        size: address(args, "size")?,
                        limit: number(args, "limit", atlas_api::DEFAULT_DATA_XREFS)?,
                    };
                    ask.end().map_err(|e| invalid(e.to_string()))?;
                    self.atlas
                        .data_xrefs(at, &ask)
                        .map(|r| pretty(json!(r)))
                        .map_err(|e| e.to_string())
                } else {
                    if args.get("size").is_some() || args.get("limit").is_some() {
                        return Err(invalid("size and limit require data: true"));
                    }
                    let sites = match (args.get("function"), args.get("address")) {
                        (Some(_), None) => self.atlas.call_sites(at, &function()?),
                        (None, Some(_)) => {
                            let address = address(args, "address")?;
                            self.atlas
                                .call_sites_at(at, library, args["image"].as_str(), address)
                        }
                        _ => return Err(invalid("give exactly one of function or address")),
                    };
                    sites.map(|r| pretty(json!(r))).map_err(|e| e.to_string())
                }
            }
            "types" => self
                .atlas
                .layouts(at, library)
                .map(|r| pretty(json!(r)))
                .map_err(|e| e.to_string()),
            "globals" => self
                .atlas
                .module_state(at, library)
                .map(|r| pretty(json!(r)))
                .map_err(|e| e.to_string()),
            "sony_constants" => {
                let value = args.get("value").map(|_| signed(args, "value"));
                let ask = atlas_api::ConstantSearch {
                    words: args["words"].as_str().unwrap_or_default().into(),
                    value: value.transpose()?,
                };
                self.atlas
                    .sony_constants(at, library, &ask)
                    .map(|found| constants_text(&found))
                    .map_err(|e| e.to_string())
            }
            _ => unreachable!("tool was validated"),
        };
        match text {
            Ok(text) => {
                let lines: Vec<_> = text.lines().collect();
                let total = lines.len();
                let from = (start - 1).min(total);
                let to = end.min(total);
                let page = lines[from..to].join("\n");
                let shown_start = if from == to { 0 } else { from + 1 };
                Ok(
                    json!({"content":[{"type":"text","text":format!("Lines {shown_start}-{to} of {total}\n{page}")}],
                    "isError":false, "_meta":{"total_lines":total,"start_line":shown_start,"end_line":to,
                    "next_line":if to < total {Some(to+1)} else {None}}}),
                )
            }
            Err(why) => Ok(json!({"content":[{"type":"text","text":why}],"isError":true})),
        }
    }

    /// The function's error codes that Sony's table in the store names, each with that one name and
    /// the source an `error_name` edit cites: the errors step's own proposals (decision-25
    /// amended 2026-12-31). Never a listing of the table.
    fn error_names(
        &self,
        at: Revision,
        function: &FunctionId,
        steps: Option<&atlas_api::Steps>,
    ) -> Result<Vec<Value>, atlas_api::Refusal> {
        let step = steps.and_then(|s| s.steps.iter().position(|s| s.kind == "errors"));
        let Some(step) = step else {
            return Ok(Vec::new());
        };
        let function = function.clone();
        let filled = self
            .atlas
            .fill_in(at, &atlas_api::StepAt { function, step })?;
        let row = |p: &atlas_api::ErrorNameProposal| {
            let Edit::ErrorName { source, .. } = &p.edit else {
                return None;
            };
            let returned: Vec<_> = p
                .returned
                .iter()
                .filter_map(|w| match w {
                    atlas_api::Where::Code { address, .. } => Some(format!("{address:#x}")),
                    _ => None,
                })
                .collect();
            matches!(source, Source::SonyName { .. }).then(|| {
                json!({"code":p.code,"name":p.name,"source":source,"in_errors":p.listed,
                    "named_now":p.held,"returned_at":returned})
            })
        };
        Ok(filled.error_names.iter().filter_map(row).collect())
    }

    pub(crate) fn tools(&self) -> Vec<Value> {
        let mut list = tools();
        list.push(submit::definition());
        list
    }
}

pub(crate) fn instructions(rules: &str) -> String {
    format!("Interpretations are guesses, not measurements; naming remains the owner's choice.\n\n{rules}")
}

/// The same rows as the GUI with no viewer-specific jump or skipped steps.
fn function_steps_value(steps: Option<&atlas_api::Steps>, reading: &atlas_api::Reading) -> Value {
    use atlas_api::{words, StepState};
    let names = steps.map(|steps| {
        let current = words::next_step(steps, |_| false);
        let rows: Vec<_> = steps
            .steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let state = if s.state == StepState::Done {
                    StepState::Done
                } else if current == Some(i) {
                    StepState::Current
                } else if s.state == StepState::Current {
                    StepState::Todo
                } else {
                    s.state
                };
                let mut row = json!({"kind":s.kind,"position":s.position,"state":s.state,
                "label":words::step_row_label(s),"value":words::step_row_value(s, state)});
                // atl-107.57: past the six registers, what the count rests on.
                if matches!(s.held, Some(atlas_api::Held::Count { count, measured: false })
                    if atlas_app::steps::reaches_the_stack(count))
                {
                    row["basis"] = s.text.as_str().into();
                }
                row
            })
            .collect();
        json!({"name":steps.name,"group":words::group(&steps.group),
            "done":steps.done,"total":steps.total,"percent":steps.percent,
            "current":current,"steps":rows})
    });
    let items: Vec<_> = reading
        .items
        .iter()
        .map(|i| {
            json!({
                "key":i.key,"label":words::reading_label(i),
                "needs":words::reading_needs(i),"reason":words::reading_reason(i),
                "stale":i.stale
            })
        })
        .collect();
    json!({"function":reading.function,"names":names,"reading":{
        "image":reading.image,"address":reading.address,
        "title":words::reading_title(reading),"complete":reading.complete(),
        "may_submit":reading.may_submit(),"items":items}})
}

/// One JSON object a line, so a page never splits one: what was compared and how it stands, then
/// each reference that differs, then each text taken as the same, then the instructions in pairs.
fn code_pairs_text(p: &atlas_api::CodePairs) -> String {
    use atlas_api::CodeBeside;
    #[derive(serde::Serialize)]
    struct Head<'a> {
        function: &'a FunctionId,
        here: &'a atlas_api::CodeSide,
        there: &'a atlas_api::CodeSide,
        code: Value,
    }
    #[derive(serde::Serialize)]
    struct Pair<'a> {
        pair: &'a atlas_api::InstructionPair,
    }
    fn line(v: &impl serde::Serialize) -> String {
        serde_json::to_string(v).expect("JSON value serializes")
    }
    let (code, differs, texts, pairs) = match &p.code {
        CodeBeside::Paired {
            level,
            instructions,
            differs,
            texts,
            pairs,
        } => (
            json!({"is":"paired","level":level,"instructions":instructions,
                "references_differ":differs.len(),"same_texts":texts.len(),"pairs":pairs.len()}),
            differs.as_slice(),
            texts.as_slice(),
            pairs.as_slice(),
        ),
        other => (json!(other), [].as_slice(), [].as_slice(), [].as_slice()),
    };
    let head = Head {
        function: &p.function,
        here: &p.here,
        there: &p.there,
        code,
    };
    // The API's addresses are numbers; here each is written as `at` and the assembly write it.
    let reference = |of: &'static str, pair: &atlas_api::ReferencePair| {
        let mut pair = json!(pair);
        for side in ["here", "there"] {
            let address = &mut pair[side]["target"]["address"];
            if let Some(at) = address.as_u64() {
                *address = json!(format!("{at:#x}"));
            }
        }
        json!({of:pair}).to_string()
    };
    std::iter::once(line(&head))
        .chain(differs.iter().map(|r| reference("reference", r)))
        .chain(texts.iter().map(|r| reference("same_text", r)))
        .chain(pairs.iter().map(|pair| line(&Pair { pair })))
        .collect::<Vec<_>>()
        .join("\n")
}

fn next_text(next: atlas_api::NextFunction) -> String {
    if next.functions.is_empty()
        && next.not_answerable.is_empty()
        && next.unavailable_images.is_empty()
        && next.unread_pull_requests.is_empty()
    {
        "nothing left".into()
    } else {
        pretty(json!(next))
    }
}

/// How many constants there are and which words they were not searched by, then each on a line of its own, as a value's `name_source` cites it.
fn constants_text(found: &atlas_api::SonyConstants) -> String {
    let shown = found.constants.len();
    let more = match found.total - shown {
        0 => "",
        _ => "; there is no next page: give more words, or the number",
    };
    let left_out = match &found.left_out[..] {
        [] => String::new(),
        words => format!(
            "; left out of the search, since they find too much, and only order the answers: {}",
            words.join(", ")
        ),
    };
    let head = format!("{shown} of {} constants{more}{left_out}", found.total);
    let line = |c: &atlas_api::SonyConstant| {
        json!({"name_source": c.source, "name_is_sonys": c.c_name}).to_string()
    };
    std::iter::once(head)
        .chain(found.constants.iter().map(line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn pretty(v: Value) -> String {
    serde_json::to_string_pretty(&v).expect("JSON value serializes")
}

fn number(args: &Value, name: &str, default: usize) -> Result<usize, (i32, String)> {
    match args.get(name) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid(format!("{name} needs a positive integer"))),
    }
}

fn tools() -> Vec<Value> {
    let mut list: Vec<Value> = [
        ("list_functions", "Atlas function list with image identities, filtered by library and optional query. view=internal lists internal functions. Returns API JSON.", vec!["library"], vec!["query", "view"]),
        ("function_c", "Decompiled C with built-in integer types in C spelling, cached for this session. function is a NID or fn_<address> from the API.", vec!["library", "function"], vec!["image"]),
        ("function_steps", "The GUI's names/ step rows and reading items, projected from Atlas steps and reading at one revision. function is a NID or fn_<address>; internal functions have reading items only. A reading item's stale field is a saved reason that no longer applies (orphan, moved or unverified). error_names, where the store's table names a code of the function: each code with its one name and the source to cite in an error_name edit, with model added; in_errors says whether the errors list holds the code (a name is taken only for one it holds, or with the code's own source as returned), named_now the name it has.", vec!["library", "function"], vec!["image"]),
        ("function_asm", "Assembly tokens with their instruction addresses. function is a NID or fn_<address>. The code of a library that nothing measures begins with a `;` line that says so.", vec!["library", "function"], vec!["image"]),
        ("assembly_range", "Bounded assembly from a decoded instruction start, including shared stubs outside functions. address/end are decimal or 0x hex strings; optional count defaults to 64 and is capped at 200 (end is exclusive and uses that cap). Stops before a following function and at the executable segment end. Every instruction states its function or outside any function.", vec!["library", "address"], vec!["image", "end"]),
        ("code_pairs", "An exported function's code on this session's platform (here) beside its code on the other platform of the project (there; other is ps4 or ps5). One JSON object a line: the first says both platforms, firmwares and images and how the code stands: paired (the same instructions, with a level: identical, same_references, or same_instructions where a callee differs), different (no pairs), not_exported, not_measured or not_read. Then each reference not shown to be the same, with both sides; a global or an internal callee is always listed, since nothing shows it is the same one. Then each same_text: a text on both sides taken as the same string up to its first NUL; look at it, since a table can begin like a text and its rest is not compared. Then the pairs, fewer than instructions where the listing ends first. The level is about this function's own instructions and the names they reach: what a callee, an import or the kernel does is not compared, nor what a global holds, so check it before a claim is carried over. A model-reading source cites the at, insn and image of the side of its own platform only, never the other side's. Writes nothing.", vec!["library", "function", "other"], vec![]),
        ("xrefs", "Incoming call sites by function or containing address. With data: true, measured global accesses overlapping [address, address+size), with kind, width, function and image; size is a positive decimal or 0x hexadecimal string. Data mode excludes function. limit defaults to 100 (1..1000), with total and truncation note. Returns API JSON and measured analysis limits.", vec!["library"], vec!["function", "address", "image", "data", "size", "limit"]),
        ("types", "API structure layouts of a library, including their evidence. Returns API JSON.", vec!["library"], vec![]),
        ("globals", "Measured module-state candidate ranges of a library. Returns API JSON.", vec!["library"], vec![]),
        ("sony_constants", "Integer constants of the system's own .NET files at this session's platform and firmware, to name a value of a constant set whose number native code shows. words: parts that the type or the field has, in any case (\"pad button\"), or a whole name, which then comes first. sce, which every name has, and a word of less than 3 letters or digits only order the answers, and at least one other word is needed beside them; value: the number, decimal or 0x hex. Give one or both. At most 20 answers, with how many there are, and no next page: take the name that one value needs, and gather no list. An error code is never among them, whatever its type is called. Each line holds a name_source for a row of constant_own or for constant_value, to which you add your model id as model. name_is_sonys: the field is a name for C of Sony's, and the value's name is that, letter for letter; otherwise the spelling of the name is yours. The number here never shows the number of the value: that is what the row's source is for. The two may differ, and then the value needs a note that says why it is the same constant.", vec!["library"], vec!["words", "value"]),
    ].into_iter().map(|(name, description, required, optional)| {
        let mut properties = serde_json::Map::new();
        for key in required.iter().chain(optional.iter()) { properties.insert((*key).into(), json!({"type":"string","minLength":1})); }
        properties.insert("start_line".into(), json!({"type":"integer","minimum":1,"description":"First line, 1-based; default 1."}));
        properties.insert("end_line".into(), json!({"type":"integer","minimum":1,"description":"Last line, inclusive; default start_line + 199. At most 200 lines per call."}));
        let mut tool = json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}});
        if name == "assembly_range" {
            tool["inputSchema"]["properties"]["count"] = json!({"type":"integer","minimum":1,"description":"Instruction count; default 64, capped at 200. Mutually exclusive with end."});
        }
        if name == "xrefs" {
            tool["inputSchema"]["properties"]["data"] = json!({"type":"boolean"});
            tool["inputSchema"]["properties"]["limit"] = json!({"type":"integer","minimum":1,"maximum":atlas_api::MAX_DATA_XREFS});
            tool["inputSchema"]["oneOf"] = json!([
                {"required":["function"],"not":{"anyOf":[{"required":["address"]},{"required":["size"]},{"required":["limit"]},{"properties":{"data":{"const":true}},"required":["data"]}]}},
                {"required":["address"],"not":{"anyOf":[{"required":["function"]},{"required":["size"]},{"required":["limit"]},{"properties":{"data":{"const":true}},"required":["data"]}]}},
                {"required":["address","size","data"],"properties":{"data":{"const":true}},"not":{"required":["function"]}}
            ]);
        }
        tool
    }).collect();
    list.push(json!({"name":"next_function",
        "description":"Next returned work with owner comment and pull request, then incomplete recursion groups bottom-up. Give library/libraries for every internal and exports last, or an ordered set/functions for transitive project callees followed by targets in dependency-compatible order. Functions holding a stale reading reason return until it is removed or saved again. Identities include platform and firmware. Empty queue says nothing left.",
        "inputSchema":{"type":"object","properties":{
            "library":{"type":"string","minLength":1},
            "libraries":{"type":"array","minItems":1,"items":{"type":"string","minLength":1}},
            "set":{"type":"string","minLength":1,"description":"Set name, or sets/<name>.list, in entry order."},
            "functions":{"type":"array","minItems":1,"items":{"type":"object","properties":{
                "library":{"type":"string","minLength":1},"function":{"type":"string","minLength":1},"image":{"type":"string","minLength":1}},
                "required":["library","function"],"additionalProperties":false}},
            "start_line":{"type":"integer","minimum":1},"end_line":{"type":"integer","minimum":1}},
            "oneOf":[{"required":["library"]},{"required":["libraries"]},{"required":["set"]},{"required":["functions"]}],"additionalProperties":false},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}}));
    list
}

/// Serve until EOF, flushing every reply so an interactive client never waits for buffering.
/// Bound incoming frames before allocating them; stdout contains protocol messages only.
pub fn serve(atlas: &dyn Atlas, mut input: impl BufRead, out: &mut dyn Write) -> io::Result<()> {
    run(Server::new(atlas), &mut input, out)
}

/// An interactive writing session: accepted submissions use Atlas's ordinary Save, never git.
pub fn serve_rw(atlas: &mut dyn Atlas, input: impl BufRead, out: &mut dyn Write) -> io::Result<()> {
    run(Server::writing(atlas, false), input, out)
}

fn run(mut server: Server<'_>, mut input: impl BufRead, out: &mut dyn Write) -> io::Result<()> {
    loop {
        let mut bytes = Vec::new();
        let read =
            std::io::Read::take(&mut input, MAX_REQUEST + 1).read_until(b'\n', &mut bytes)?;
        if read == 0 {
            return Ok(());
        }
        if read as u64 > MAX_REQUEST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "MCP request exceeds 1 MiB",
            ));
        }
        let reply = match serde_json::from_slice(&bytes) {
            Ok(v) => server.message(v),
            Err(_) => Some(error(Value::Null, -32700, "Parse error")),
        };
        if let Some(reply) = reply {
            serde_json::to_writer(&mut *out, &reply)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
}

#[cfg(test)]
#[path = "mcp/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mcp/submit_tests.rs"]
pub(crate) mod submit_tests;
