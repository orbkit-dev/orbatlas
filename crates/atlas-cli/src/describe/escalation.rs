// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Native tool messages over the same transport, dispatched by the MCP server.
use std::num::NonZeroUsize;

use atlas_api::Atlas;
use serde::Serialize;
use serde_json::{json, Value};

use super::{Context, Io, Transport};

const PREFIX: &str = include_str!("escalation-prefix.txt");
pub(super) const DEFAULT_MAX_TOOL_CALLS: &str = "16";

pub(super) struct Config {
    pub model: String,
    pub max_tool_calls: NonZeroUsize,
    pub max_refusals: NonZeroUsize,
    pub writable: bool,
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Outcome {
    pub accepted: bool,
    pub failure: Option<String>,
    pub tool_calls: usize,
    pub refusals: usize,
    pub usage: Vec<Value>,
    pub refused: Vec<Value>,
}

pub(super) fn request(
    context: &Context,
    model: &str,
    server: &crate::mcp::Server<'_>,
    pass: super::Pass,
) -> Value {
    request_with_rules(context, model, server, pass, crate::mcp::MODEL_RULES)
}

pub(super) fn request_with_rules(
    context: &Context,
    model: &str,
    server: &crate::mcp::Server<'_>,
    pass: super::Pass,
    rules: &str,
) -> Value {
    let prefix = match pass {
        super::Pass::First => PREFIX,
        super::Pass::Doc => include_str!("doc-escalation-prefix.txt"),
    };
    let tools: Vec<_> = server
        .tools()
        .into_iter()
        .filter(|t| t["annotations"]["readOnlyHint"] == true || t["name"] == "submit_function")
        .map(|t| {
            json!({"type":"function","function":{
            "name":t["name"],"description":t["description"],"parameters":t["inputSchema"]}})
        })
        .collect();
    json!({"model":model,"stream":false,"temperature":0,"tools":tools,
        "messages":[{"role":"system","content":format!("{prefix}\n{rules}")},
            {"role":"user","content":format!("FUNCTION_CONTEXT\n{}",
                json!({"model":model,"context":context}))}]})
}

#[cfg(test)]
pub(super) fn run(
    atlas: &mut dyn Atlas,
    context: &Context,
    config: &Config,
    transport: &dyn Transport,
    io: &mut Io<'_>,
) -> Outcome {
    run_pass(atlas, context, config, transport, io, super::Pass::First)
}

pub(super) fn run_pass(
    atlas: &mut dyn Atlas,
    context: &Context,
    config: &Config,
    transport: &dyn Transport,
    io: &mut Io<'_>,
    pass: super::Pass,
) -> Outcome {
    let mut server = if config.writable {
        crate::mcp::Server::writing(atlas, true)
    } else {
        crate::mcp::Server::new(atlas)
    };
    // Nothing from the typed-answer conversation is an input to this request.
    let mut request = request(context, &config.model, &server, pass);
    let mut outcome = Outcome::default();
    let result = (|| {
        loop {
            let mut usage = Value::Null;
            let response = super::completion(&request, transport, io, &mut usage);
            outcome.usage.push(usage);
            let message = super::transport::tool_message(response?)?;
            let calls = message["tool_calls"].as_array().expect("validated calls");
            request["messages"]
                .as_array_mut()
                .unwrap()
                .push(message.clone());
            for call in calls {
                if outcome.tool_calls >= config.max_tool_calls.get() {
                    return Err("tool-call limit reached".into());
                }
                outcome.tool_calls += 1;
                let name = call["function"]["name"].as_str().unwrap();
                let result = (|| {
                    let args: Value =
                        serde_json::from_str(call["function"]["arguments"].as_str().unwrap())
                            .map_err(|_| (-32602, "arguments must contain JSON".into()))?;
                    if name == "submit_function"
                        && (args["library"] != context.function.library
                            || args["function"] != context.function.function
                            || args["model"] != config.model)
                    {
                        return Err((
                            -32602,
                            "submit only this function with the escalation model id".into(),
                        ));
                    }
                    if name == "submit_function" {
                        let batch: atlas_api::Edit = serde_json::from_value(args["batch"].clone())
                            .map_err(|_| (-32602, "batch needs Atlas Edit JSON".into()))?;
                        if !super::batch::allowed(context, pass, &batch) {
                            return Err((-32602, pass.refusal().into()));
                        }
                    }
                    if name != "submit_function"
                        && !server.tools().iter().any(|tool| {
                            tool["name"] == name && tool["annotations"]["readOnlyHint"] == true
                        })
                    {
                        return Err((
                            -32602,
                            "only read-only tools and submit_function are allowed".into(),
                        ));
                    }
                    // This is the same dispatcher and --rw permission check as atlas-cli mcp.
                    server.call(&json!({"name":name,"arguments":args}))
                })();
                let result = result.unwrap_or_else(|(code, message)|
                    json!({"isError":true,"error":{"code":code,"message":message}}));
                let structured = result.get("structuredContent").unwrap_or(&result).clone();
                request["messages"].as_array_mut().unwrap().push(json!({
                    "role":"tool","tool_call_id":call["id"],
                    "content":serde_json::to_string(&structured).expect("MCP result serializes")}));
                if name == "submit_function" && structured.get("applied").is_some() {
                    outcome.accepted = true;
                    return Ok(());
                }
                if result["isError"] == true {
                    outcome.refusals += 1;
                    outcome.refused.push(structured);
                    if outcome.refusals >= config.max_refusals.get() {
                        return Err("escalation refusal limit reached".into());
                    }
                }
            }
            if outcome.tool_calls >= config.max_tool_calls.get() {
                return Err("tool-call limit reached".into());
            }
        }
    })();
    outcome.failure = result.err();
    outcome
}
