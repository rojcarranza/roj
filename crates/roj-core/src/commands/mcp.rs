//! `roj mcp`: serves four tools, `route`, `load`, `done` and `run`, over standard input and
//! output, for a host that has no terminal (ADR-0023). Each tool calls the same function the
//! command does. `route`, `load` and `done` return its result as JSON text, and `run` returns the
//! tool's own streams; a refusal reads the same in both.
//!
//! This is the only place an async runtime starts, and it is a current-thread one, built only
//! when this command runs. Roj connects to no MCP server: it is never a client.

use crate::commands::done::{DoneArgs, done};
use crate::commands::load::{LoadArgs, load};
use crate::commands::route::{RouteArgs, route};
use crate::commands::run::{Input, RunArgs, Sink, run};
use crate::error::{Error, Kind, Result};
use crate::output::{Format, Output, render_error};
use crate::registry::Ctx;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::sync::Arc;

/// What a call may return of each stream. A model reads this, so it is bounded.
const STREAM_CAP: usize = 256 * 1024;

/// What `load` returns of each skill's `SKILL.md`. The chat tab has no way to open the path,
/// so the text is the only way the skill reaches the model there; the rest of the skill's
/// files stay behind the path.
const SKILL_TEXT_CAP: usize = 32 * 1024;

pub fn mcp(mut ctx: Ctx) -> Result<()> {
    // Claude Desktop starts the server in its install folder, which each update renames.
    ctx.folder_names_project = false;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|e| Error::io("the MCP runtime", &e))?;
    let handler = Server { ctx: Arc::new(ctx) };
    let served = runtime.block_on(async {
        let running = handler
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| Error::new(Kind::Io, format!("cannot start the MCP server: {e}")))?;
        running
            .waiting()
            .await
            .map_err(|e| Error::new(Kind::Io, format!("the MCP server stopped: {e}")))
    });
    // A read of standard input cannot be cancelled; do not wait for it once the client left.
    runtime.shutdown_background();
    served.map(|_| ())
}

#[derive(Clone)]
struct Server {
    ctx: Arc<Ctx>,
}

fn schema(value: &Value) -> JsonObject {
    value.as_object().cloned().unwrap_or_default()
}

fn tools() -> Vec<Tool> {
    let text = json!({"type": "string"});
    let strings = json!({"type": "array", "items": {"type": "string"}});
    vec![
        Tool::new(
            "route",
            "Name the registered skills and tools that fit a need, with reasons, and the playbook if one fits; a skill the need names is the whole plan. Sources this computer follows are updated first.",
            schema(&json!({
                "type": "object",
                "properties": {
                    "need": {"type": "string", "description": "What you need, in your own words"},
                    "kind": {"type": "string", "description": "idea, feature, bug, refactor, review, research, docs, other or act"},
                    "limit": {"type": "integer", "description": "How many candidates, at most five"}
                },
                "required": ["need"]
            })),
        ),
        Tool::new(
            "load",
            "Return each registered skill's SKILL.md text (cut at 32 KiB) and where its files are, and start or extend a run.",
            schema(&json!({
                "type": "object",
                "properties": {
                    "names": strings,
                    "run": {"type": "string", "description": "Add these skills to a run an earlier load started"},
                    "need": text, "kind": text, "playbook": text, "mode": text
                },
                "required": ["names"]
            })),
        ),
        Tool::new(
            "done",
            "Close a run with how it ended.",
            schema(&json!({
                "type": "object",
                "properties": {
                    "run": text,
                    "outcome": {"type": "string", "description": "done, partial or dropped"},
                    "note": text
                },
                "required": ["run", "outcome"]
            })),
        ),
        Tool::new(
            "run",
            "Start a registered tool that stays on this machine and return its output and exit code. A tool or a plan step that acts outside this machine is refused here, because no yes can be recorded without a terminal.",
            schema(&json!({
                "type": "object",
                "properties": {
                    "tool": {"type": "string", "description": "The registered tool's name"},
                    "args": {"type": "array", "items": {"type": "string"}, "description": "Passed to the tool exactly as given"},
                    "run": {"type": "string", "description": "The run to record the call in"},
                    "step": {"type": "integer"}
                },
                "required": ["tool"]
            })),
        ),
    ]
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("roj", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Roj routes a need to registered skills and tools. Call route, then load, then \
                 done; call run to start a registered tool that stays on this machine.",
            )
    }

    // The trait fixes `async fn`; the work behind it is synchronous.
    #[allow(clippy::unused_async_trait_impl)]
    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    #[allow(clippy::unused_async_trait_impl)]
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        let args = request.arguments.unwrap_or_default();
        let result = match request.name.as_ref() {
            "route" => route_call(&self.ctx, &args),
            "load" => load_call(&self.ctx, &args),
            "done" => done_call(&self.ctx, &args),
            "run" => run_call(&self.ctx, &args),
            other => {
                return Err(ErrorData::invalid_params(
                    format!("no tool named {other}"),
                    None,
                ));
            }
        };
        Ok(result.unwrap_or_else(|e| refusal(&e)).into())
    }
}

fn text_result(out: &Output) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(out.render(Format::Json))])
}

/// A refusal or failure reads as the program's own, with its next step.
fn refusal(err: &Error) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(render_error(err, Format::Json))])
}

fn string(args: &JsonObject, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

fn required(args: &JsonObject, key: &str) -> Result<String> {
    string(args, key).ok_or_else(|| {
        Error::new(
            Kind::Usage,
            format!("the {key} argument is required and is text"),
        )
    })
}

fn strings(args: &JsonObject, key: &str) -> Result<Vec<String>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| Error::new(Kind::Usage, format!("{key} holds text items only")))
            })
            .collect(),
        Some(_) => Err(Error::new(Kind::Usage, format!("{key} is a list of text"))),
    }
}

fn route_call(ctx: &Ctx, args: &JsonObject) -> Result<CallToolResult> {
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(5, |n| usize::try_from(n).unwrap_or(5));
    let result = route(
        ctx,
        &RouteArgs {
            need: required(args, "need")?,
            kind: string(args, "kind"),
            limit,
            host: Some("claude-desktop-chat".into()),
            refresh: true,
            no_terminal: true,
            words: Vec::new(),
        },
    )?;
    Ok(text_result(&Output::of(&result)?))
}

fn load_call(ctx: &Ctx, args: &JsonObject) -> Result<CallToolResult> {
    let result = load(
        ctx,
        &LoadArgs {
            names: strings(args, "names")?,
            scope: None,
            run: string(args, "run"),
            need: string(args, "need"),
            kind: string(args, "kind"),
            host: Some("claude-desktop-chat".into()),
            playbook: string(args, "playbook"),
            mode: string(args, "mode"),
        },
    )?;
    let mut out = Output::of(&result)?;
    out.amend_json(|json| {
        let skills = json.get_mut("loaded").and_then(Value::as_array_mut);
        for (entry, skill) in skills.into_iter().flatten().zip(&result.loaded) {
            let Some(entry) = entry.as_object_mut() else {
                continue;
            };
            // The chat gets the longer text below instead of the command's.
            entry.shift_remove("text");
            entry.shift_remove("text_left_out");
            match skill_text(std::path::Path::new(&skill.path)) {
                Ok((text, cut)) => {
                    entry.insert("text".into(), json!(text));
                    entry.insert("text_cut".into(), json!(cut));
                }
                Err(e) => {
                    entry.insert(
                        "text_error".into(),
                        json!(format!("cannot read SKILL.md: {e}")),
                    );
                }
            }
        }
    });
    Ok(text_result(&out))
}

/// A skill's `SKILL.md` cut at `SKILL_TEXT_CAP` bytes, and whether it was cut.
fn skill_text(dir: &std::path::Path) -> std::io::Result<(String, bool)> {
    let bytes = std::fs::read(dir.join("SKILL.md"))?;
    let cut = bytes.len() > SKILL_TEXT_CAP;
    let kept = &bytes[..bytes.len().min(SKILL_TEXT_CAP)];
    Ok((String::from_utf8_lossy(kept).into_owned(), cut))
}

fn done_call(ctx: &Ctx, args: &JsonObject) -> Result<CallToolResult> {
    let result = done(
        ctx,
        &DoneArgs {
            run: required(args, "run")?,
            outcome: required(args, "outcome")?,
            note: string(args, "note"),
            wiki: None,
        },
    )?;
    Ok(text_result(&Output::of(&result)?))
}

/// The tool's two streams, each cut at `STREAM_CAP` with a note.
#[derive(Default)]
struct Collect {
    out: Vec<u8>,
    err: Vec<u8>,
    cut: bool,
}

impl Collect {
    fn keep(buf: &mut Vec<u8>, bytes: &[u8], cut: &mut bool) {
        let room = STREAM_CAP.saturating_sub(buf.len());
        buf.extend_from_slice(&bytes[..bytes.len().min(room)]);
        *cut |= bytes.len() > room;
    }
}

impl Sink for Collect {
    fn stdout(&mut self, bytes: &[u8]) {
        Self::keep(&mut self.out, bytes, &mut self.cut);
    }

    fn stderr(&mut self, bytes: &[u8]) {
        Self::keep(&mut self.err, bytes, &mut self.cut);
    }
}

fn run_call(ctx: &Ctx, args: &JsonObject) -> Result<CallToolResult> {
    let step = args
        .get("step")
        .and_then(Value::as_u64)
        .map(|n| usize::try_from(n).unwrap_or(usize::MAX));
    let mut sink = Collect::default();
    let done = run(
        ctx,
        &RunArgs {
            tool: required(args, "tool")?,
            args: strings(args, "args")?
                .into_iter()
                .map(OsString::from)
                .collect(),
            run: string(args, "run"),
            step,
            host: Some("claude-desktop-chat".into()),
            input: Input::Null,
            no_terminal: true,
        },
        &mut sink,
    )?;
    let stdout = String::from_utf8_lossy(&sink.out).into_owned();
    let stderr = String::from_utf8_lossy(&sink.err).into_owned();
    let mut content = Vec::new();
    for text in [&stdout, &stderr] {
        if !text.is_empty() {
            content.push(ContentBlock::text(text.clone()));
        }
    }
    if sink.cut {
        content.push(ContentBlock::text(format!(
            "[output cut: Roj returns at most {} KiB of each stream]",
            STREAM_CAP / 1024
        )));
    }
    if done.exit_code != 0 || content.is_empty() {
        content.push(ContentBlock::text(format!("exit code: {}", done.exit_code)));
    }
    let mut result = if done.exit_code == 0 {
        CallToolResult::success(content)
    } else {
        CallToolResult::error(content)
    };
    result.structured_content = Some(json!({
        "exit_code": done.exit_code,
        "stdout": stdout,
        "stderr": stderr,
        "record_error": done.record_error,
    }));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Source: docs/tech-spec.md, `roj mcp` Output: `load` adds the `SKILL.md` text, cut at 32 KiB.
    #[test]
    fn a_skill_text_over_the_limit_is_cut_at_32_kib_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("SKILL.md"), "a".repeat(40 * 1024)).unwrap();
        let (text, cut) = skill_text(dir.path()).unwrap();
        assert_eq!(text.len(), 32 * 1024);
        assert!(cut);
    }

    /// Source: docs/tech-spec.md, `roj mcp` Output: `text_cut` is true only when the text was cut.
    #[test]
    fn a_skill_text_within_the_limit_comes_whole() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("SKILL.md"), "---\nname: x\n---\n").unwrap();
        let (text, cut) = skill_text(dir.path()).unwrap();
        assert_eq!(text, "---\nname: x\n---\n");
        assert!(!cut);
    }
}
