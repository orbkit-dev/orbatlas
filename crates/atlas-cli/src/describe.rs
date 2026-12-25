// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One fresh conversation per function. All project context comes through Atlas.
mod answer;
mod batch;
mod compact;
mod config;
mod doc;
mod escalation;
mod run;
mod transport;

use std::collections::{BTreeMap, BTreeSet};

use atlas_api::{Atlas, FieldOf, FunctionC, FunctionId, Listing, Subject, TypeAt};
use serde::Serialize;
use serde_json::{json, Value};

use atlas_app::commands::Io;
use transport::Transport;

const PREFIX: &str = include_str!("describe/prefix.txt");
const SCHEMA: &str = include_str!("describe/answer.schema.json");

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Pass {
    #[default]
    First,
    Doc,
}

impl Pass {
    fn read(p: &crate::args::Parsed) -> Result<Self, String> {
        match p.value("--pass").unwrap_or("first") {
            "first" => Ok(Self::First),
            "doc" if p.value("--base").is_none_or(|base| base == "main") => Ok(Self::Doc),
            "doc" => Err("--pass doc uses the accepted main reference; --base must be main".into()),
            _ => Err("--pass needs first or doc".into()),
        }
    }

    fn refusal(self) -> &'static str {
        match self {
            Self::First => batch::FIRST_PASS_REFUSAL,
            Self::Doc => doc::REFUSAL,
        }
    }
}

struct Context {
    function: FunctionId,
    nids: Vec<String>,
    c: FunctionC,
    assembly: Listing,
    declaration: Declaration,
    types: Vec<atlas_api::TypeCard>,
    layouts: Vec<atlas_api::Layout>,
    accepted_callees: Vec<Value>,
    unavailable_callees: Vec<Value>,
    callers: atlas_api::CallerSummary,
    reading: atlas_api::Reading,
    steps: Vec<Value>,
    documentation_items: Option<Vec<String>>,
}

impl Serialize for Context {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        compact::context(self).serialize(serializer)
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum Declaration {
    Public(atlas_api::Declaration),
    Internal(atlas_api::Internal),
}

/// The only callee projection: saved choices, without citations or generated evidence prose.
#[derive(Serialize)]
struct CalleeChoice {
    of: FieldOf,
    value: Vec<String>,
}

fn accepted_callee(function: &FunctionId, choices: Vec<CalleeChoice>) -> Option<Value> {
    let choices: Vec<_> = choices
        .into_iter()
        .filter(|c| c.value.iter().any(|v| !v.trim().is_empty()))
        .collect();
    (!choices.is_empty()).then(|| json!({"function":function,"choices":choices}))
}

fn context(atlas: &dyn Atlas, function: &FunctionId) -> Result<Context, String> {
    let at = atlas.revision();
    let read = |e: atlas_api::Refusal| e.to_string();
    let c = atlas.function_c(at, function).map_err(read)?;
    let assembly = atlas.listing(at, function).map_err(read)?;
    if c.image.is_none() || c.image != assembly.image {
        return Err("C and assembly must name the same image".into());
    }
    let declaration = if function.function.starts_with("fn_") {
        Declaration::Internal(atlas.internal(at, function).map_err(read)?)
    } else {
        Declaration::Public(atlas.declaration(at, function).map_err(read)?)
    };
    let mut names = atlas_app::api::code::model_c_type_names(&c);
    let mut calls = BTreeSet::new();
    for line in &c.lines {
        for token in &line.tokens {
            match &token.subject {
                Some(Subject::Type { name }) => {
                    names.insert(name.clone());
                }
                Some(Subject::Field { structure, .. }) => {
                    names.insert(structure.clone());
                }
                _ => {}
            }
        }
        for call in &line.calls {
            if !call.passed {
                if let Some(target) = &call.target {
                    calls.insert(target.clone());
                }
            }
        }
    }
    let mut types = Vec::new();
    for name in &names {
        types.push(
            atlas
                .type_card(
                    at,
                    &TypeAt {
                        function: function.clone(),
                        name: name.clone(),
                    },
                )
                .map_err(read)?,
        );
    }
    let mut layouts = Vec::new();
    let mut rows = atlas.layouts(at, &function.library).map_err(read)?.rows;
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    let key_prefix = format!("{}:{}:", function.library, function.function);
    for row in rows {
        if row.key.starts_with(&key_prefix) || row.name.as_ref().is_some_and(|n| names.contains(n))
        {
            layouts.push(atlas.layout(at, &row.key).map_err(read)?);
        }
    }
    for line in &assembly.lines {
        for call in &line.line.calls {
            if !call.passed {
                if let Some(target) = &call.target {
                    calls.insert(target.clone());
                }
            }
        }
    }
    let mut lists = BTreeMap::new();
    let mut accepted_callees = Vec::new();
    let mut unavailable_callees = Vec::new();
    for target in calls {
        // Choices and identity survive unavailable code. Ask the same image read path for
        // availability before projecting choices; public forms alone need no binary.
        if let Err(e) = atlas.listing(at, &target) {
            unavailable_callees.push(json!({"function":target,"why":e.to_string()}));
            continue;
        }
        // Internal choices live in annotations/, and are absent from the public function list.
        if target.function.starts_with("fn_") {
            match atlas.internal(at, &target) {
                Ok(internal) => {
                    let mut choices = Vec::new();
                    if let Some(name) = internal.name {
                        choices.push(CalleeChoice {
                            of: FieldOf::Name,
                            value: vec![name],
                        });
                    }
                    if let Some(prototype) = internal.prototype {
                        choices.push(CalleeChoice {
                            of: FieldOf::Returns,
                            value: vec![prototype.returns],
                        });
                        choices.push(CalleeChoice {
                            of: FieldOf::Arity,
                            value: vec![prototype.params.len().to_string()],
                        });
                        for (index, param) in prototype.params.into_iter().enumerate() {
                            choices.push(CalleeChoice {
                                of: FieldOf::Param {
                                    index,
                                    part: atlas_api::Part::Name,
                                },
                                value: vec![param.name],
                            });
                            choices.push(CalleeChoice {
                                of: FieldOf::Param {
                                    index,
                                    part: atlas_api::Part::Type,
                                },
                                value: vec![param.ty],
                            });
                        }
                    }
                    if let Some(description) =
                        internal.description.filter(|d| !d.sources.is_empty())
                    {
                        choices.push(CalleeChoice {
                            of: FieldOf::Doc { param: None },
                            value: vec![description.text],
                        });
                    }
                    accepted_callees.extend(accepted_callee(&target, choices));
                }
                Err(e) => unavailable_callees.push(json!({"function":target,"why":e.to_string()})),
            }
            continue;
        }
        let list = lists
            .entry(target.library.clone())
            .or_insert_with(|| atlas.function_list(at, &atlas_api::ListQuery::of(&target.library)));
        let rows = match list {
            Ok(list) => list.groups.iter().flat_map(|g| &g.rows).collect::<Vec<_>>(),
            Err(e) => {
                unavailable_callees.push(json!({"function":target,"why":e.to_string()}));
                continue;
            }
        };
        let Some(row) = rows
            .iter()
            .find(|row| row.function == target && !row.contradiction)
        else {
            continue;
        };
        let mut choices = Vec::new();
        // A public name is accepted by its NID, without a separate source.
        if row.named {
            choices.push(CalleeChoice {
                of: FieldOf::Name,
                value: vec![row.name.clone()],
            });
        }
        match atlas.steps(at, &target) {
            Ok(steps) => {
                for (step, _) in steps.steps.iter().enumerate() {
                    let fill = atlas
                        .fill_in(
                            at,
                            &atlas_api::StepAt {
                                function: target.clone(),
                                step,
                            },
                        )
                        .map_err(read)?;
                    choices.extend(
                        fill.fields
                            .into_iter()
                            .filter(|field| {
                                field.source.is_some()
                                    && !field.unsourced
                                    && matches!(
                                        field.of,
                                        FieldOf::Returns
                                            | FieldOf::Param { .. }
                                            | FieldOf::Doc { .. }
                                            | FieldOf::ReturnsDoc
                                            | FieldOf::Error
                                            | FieldOf::Arity
                                    )
                            })
                            .map(|field| CalleeChoice {
                                of: field.of,
                                value: field.value,
                            }),
                    );
                }
            }
            Err(e) => unavailable_callees.push(json!({"function":target,"why":e.to_string()})),
        }
        accepted_callees.extend(accepted_callee(&target, choices));
    }
    let nids = assembly.exports.clone();
    Ok(Context {
        documentation_items: None,
        function: function.clone(),
        nids,
        c,
        assembly,
        declaration,
        types,
        layouts,
        accepted_callees,
        unavailable_callees,
        callers: atlas_api::CallerSummary::from_sites(atlas.call_sites(at, function)),
        reading: atlas.reading(at, function).map_err(read)?,
        steps: if function.function.starts_with("fn_") {
            Vec::new()
        } else {
            atlas
                .steps(at, function)
                .map_err(read)?
                .steps
                .iter()
                .map(|step| json!({"key": atlas_api::words::step_key(step), "step": step}))
                .collect()
        },
    })
}

struct Prompt {
    prefix: String,
    function: String,
}

impl Prompt {
    fn new(context: &Context) -> Self {
        Self::for_pass(context, Pass::First)
    }

    fn for_pass(context: &Context, pass: Pass) -> Self {
        Self::with_rules(context, pass, crate::mcp::MODEL_RULES)
    }

    fn with_rules(context: &Context, pass: Pass, rules: &str) -> Self {
        let (prefix, schema) = match pass {
            Pass::First => (PREFIX, SCHEMA),
            Pass::Doc => (doc::PREFIX, doc::SCHEMA),
        };
        Self {
            prefix: format!("{prefix}\n{rules}\nOUTPUT_SCHEMA\n{schema}"),
            function: format!(
                "FUNCTION_CONTEXT\n{}",
                serde_json::to_string(context).expect("API context serializes")
            ),
        }
    }

    fn request(&self, model: &str) -> Value {
        json!({"model":model,"stream":false,"temperature":0,
            "response_format":{"type":"json_object"},
            "messages":[{"role":"system","content":self.prefix},{"role":"user","content":self.function}]})
    }
}

pub(super) fn instructions(listing: &Listing) -> BTreeMap<u64, String> {
    listing
        .lines
        .iter()
        .filter_map(|line| {
            let address = line.address?;
            let text = atlas_app::reading::instruction_text(
                line.address,
                line.note_at,
                line.line.tokens.iter().map(|t| t.text.as_str()),
            );
            Some((address, text))
        })
        .collect()
}

/// Tokens are printed before parsing the answer, including a refused answer. Missing provider
/// metrics are unknown, never silently reported as zero.
fn dry_run(
    atlas: &dyn Atlas,
    function: &FunctionId,
    model: &str,
    transport: &dyn Transport,
    io: &mut Io<'_>,
) -> Result<batch::Proposal, String> {
    proposal(atlas, function, model, transport, io, &mut Value::Null)
}

fn proposal(
    atlas: &dyn Atlas,
    function: &FunctionId,
    model: &str,
    transport: &dyn Transport,
    io: &mut Io<'_>,
    usage: &mut Value,
) -> Result<batch::Proposal, String> {
    let context = context(atlas, function)?;
    Conversation::new(context, model).proposal(atlas, transport, io, usage)
}

/// Owned by one function only. Retries keep the exact assistant answer and the gate's
/// structured refusal; a new function constructs a new conversation and context.
struct Conversation {
    context: Context,
    model: String,
    request: Value,
    pass: Pass,
}

impl Conversation {
    fn new(context: Context, model: &str) -> Self {
        Self::for_pass(context, model, Pass::First)
    }

    fn for_pass(context: Context, model: &str, pass: Pass) -> Self {
        Self {
            request: if pass == Pass::First {
                Prompt::new(&context)
            } else {
                Prompt::for_pass(&context, pass)
            }
            .request(model),
            context,
            model: model.into(),
            pass,
        }
    }

    fn proposal(
        &mut self,
        atlas: &dyn Atlas,
        transport: &dyn Transport,
        io: &mut Io<'_>,
        usage: &mut Value,
    ) -> Result<batch::Proposal, String> {
        let answer = self.answer(transport, io, usage)?;
        self.convert(atlas, answer)
    }

    fn answer(
        &mut self,
        transport: &dyn Transport,
        io: &mut Io<'_>,
        usage: &mut Value,
    ) -> Result<answer::TypedAnswer, String> {
        let text = complete(&self.request, transport, io, usage)?;
        self.messages()
            .push(json!({"role":"assistant","content":text}));
        let instructions = instructions(&self.context.assembly);
        match self.pass {
            Pass::First => answer::parse(&text, &instructions).map(answer::TypedAnswer::First),
            Pass::Doc => doc::parse(&text, &instructions).map(answer::TypedAnswer::Doc),
        }
    }

    fn convert(
        &self,
        atlas: &dyn Atlas,
        answer: answer::TypedAnswer,
    ) -> Result<batch::Proposal, String> {
        let mut proposal = match answer {
            answer::TypedAnswer::Doc(answer) => doc::convert(answer, &self.context, &self.model),
            answer::TypedAnswer::First(answer) => batch::convert(
                answer,
                &self.context.function,
                &self.model,
                self.context
                    .c
                    .image
                    .as_deref()
                    .expect("context checks image"),
            ),
        }?;
        // The documentation pass is not given a function with a stale reason (run.rs).
        if self.pass == Pass::First {
            batch::remove_stale_reasons(atlas, &self.context.reading, &self.model, &mut proposal)?;
        }
        if !batch::allowed(&self.context, self.pass, &proposal.batch) {
            return Err(self.pass.refusal().into());
        }
        Ok(proposal)
    }

    fn refused(&mut self, refusal: &atlas_api::SubmitRefusal) {
        // MCP returns this exact serialized gate value as structuredContent. Do not
        // flatten identities, sources or the shared GUI labels and reasons into prose.
        self.messages().push(json!({"role":"user","content":
            serde_json::to_string(refusal).expect("API refusal serializes")}));
    }

    fn messages(&mut self) -> &mut Vec<Value> {
        self.request["messages"]
            .as_array_mut()
            .expect("prompt messages")
    }
}

fn complete(
    request: &Value,
    transport: &dyn Transport,
    io: &mut Io<'_>,
    usage: &mut Value,
) -> Result<String, String> {
    let value = completion(request, transport, io, usage)?;
    let wire: transport::Completion = serde_json::from_value(value)
        .map_err(|_| "OpenRouter completion is missing or has invalid fields".to_string())?;
    wire.answer().map(str::to_owned)
}

fn completion(
    request: &Value,
    transport: &dyn Transport,
    io: &mut Io<'_>,
    usage: &mut Value,
) -> Result<Value, String> {
    *usage = Value::Null;
    let response = match transport.complete(request) {
        Ok(response) => response,
        Err(error) => {
            io.err(&transport::usage_report(&Value::Null));
            return Err(error.to_string());
        }
    };
    let value: Value = match serde_json::from_str(&response) {
        Ok(value) => value,
        Err(_) => {
            io.err(&transport::usage_report(&Value::Null));
            return Err("OpenRouter returned malformed completion JSON".into());
        }
    };
    *usage = value.get("usage").cloned().unwrap_or(Value::Null);
    io.err(&transport::usage_report(&value));
    Ok(value)
}

/// The command's project boundary, shared by production and filesystem tests.
fn project_dry_run(
    p: &crate::args::Parsed,
    locator: &atlas_app::commands::Locator,
    settings: Result<atlas_app::settings::Settings, atlas_app::settings::Unlocated>,
    function: &FunctionId,
    model: &str,
    transport: &dyn Transport,
    io: &mut Io<'_>,
) -> Result<batch::Proposal, String> {
    let root = std::path::Path::new(p.value("--project").unwrap_or("."));
    let opened = crate::open_project(p, root, locator, settings)?;
    for finding in &opened.findings {
        io.err(finding);
    }
    dry_run(&opened.app, function, model, transport, io)
}

pub fn validate(p: &crate::args::Parsed) -> Result<(), String> {
    let pass = Pass::read(p)?;
    if p.has("--dry-run") && pass == Pass::Doc {
        return Err("--pass doc needs a committed-reference run, without --dry-run".into());
    }
    config::Ladder::read(p)?;
    let run_flags = [
        "--limit",
        "--branch",
        "--base",
        "--author-email",
        "--worktree",
        "--remote",
        "--functions-per-batch",
        "--max-refusals",
        "--confidence-threshold",
        "--escalate-with",
        "--max-tool-calls",
        "--escalation-max-refusals",
    ];
    if p.has("--dry-run") {
        if p.positional.len() != 2
            || run_flags.iter().any(|flag| p.value(flag).is_some())
            || !p.all("--escalate-through").is_empty()
        {
            return Err(
                "describe --dry-run takes a library and function, without run flags".into(),
            );
        }
    } else {
        if p.positional.len() != 1 {
            return Err("describe takes one library or set; use --dry-run for one function".into());
        }
        for flag in ["--branch", "--author-email", "--worktree", "--remote"] {
            if p.value(flag).is_none_or(|s| s.trim().is_empty()) {
                return Err(format!("describe needs {flag}"));
            }
        }
        for flag in ["--limit", "--functions-per-batch"] {
            if let Some(value) = p.value(flag) {
                if value.parse::<std::num::NonZeroUsize>().is_err() {
                    return Err(format!("{flag} needs a positive function count"));
                }
            }
        }
    }
    Ok(())
}

pub fn run(p: &crate::args::Parsed, io: &mut Io<'_>) -> i32 {
    let result = (|| {
        let ladder = config::Ladder::read(p)?;
        let model = ladder.model.as_str();
        let transport = transport::OpenRouter::from_env(ladder.timeout)?;
        if !p.has("--dry-run") {
            return run::project(p, model, &transport, io);
        }
        let function = FunctionId::base(p.positional[0].clone(), p.positional[1].clone());
        let answer = project_dry_run(
            p,
            &atlas_app::commands::Locator::from_process(),
            atlas_app::settings::Settings::located(),
            &function,
            model,
            &transport,
            io,
        )?;
        serde_json::to_writer_pretty(&mut *io.out, &answer)
            .map_err(|_| "could not write dry-run answer")?;
        std::io::Write::write_all(io.out, b"\n").map_err(|_| "could not write dry-run answer")?;
        Ok::<(), String>(())
    })();
    match result {
        Ok(()) => 0,
        Err(why) => {
            io.err(&format!("REFUSED  {why}"));
            1
        }
    }
}

#[cfg(test)]
mod tests;
