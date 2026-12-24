use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use archa_api::ipc::{IpcClient, discovery_path};
use archa_api::{Api, ApiError};
use serde_json::{Value, json};

use crate::Result;

const PROTOCOL_VERSION: &str = "2025-06-18";

struct AutoBackend {
    data_dir: PathBuf,
    pipe: Mutex<Option<IpcClient>>,
    headless: Mutex<Option<Arc<Api>>>,
}

enum Backend {
    /// Explicit in-process `Api` (used by unit tests with `Api::in_memory()`).
    Direct(Arc<Api>),
    /// Live proxy to the running desktop pipe when available, falling back to headless `Api` on `data_dir`.
    Auto(Box<AutoBackend>),
}

/// Optional default document and caller identity bound to an [`McpServer`] instance
/// (via CLI flags `--doc` / `--agent` / `--thread` or env vars `ARCHA_DOC_ID` / `ARCHA_AGENT` / `ARCHA_THREAD_ID`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerBinding {
    pub doc: Option<String>,
    pub agent: Option<String>,
    pub thread_id: Option<String>,
}

pub struct McpServer {
    backend: Backend,
    binding: ServerBinding,
}

impl McpServer {
    /// Creates an MCP server wired directly to an in-process [`Api`].
    #[must_use]
    pub fn new(api: Arc<Api>) -> Self {
        Self {
            backend: Backend::Direct(api),
            binding: ServerBinding::default(),
        }
    }

    /// Creates an MCP server that proxies to the running desktop for `data_dir` over local IPC, falling back to a
    /// headless [`Api`] on the same `data_dir` when the desktop is not running.
    #[must_use]
    pub fn in_data_dir(data_dir: PathBuf) -> Self {
        Self {
            backend: Backend::Auto(Box::new(AutoBackend {
                data_dir,
                pipe: Mutex::new(None),
                headless: Mutex::new(None),
            })),
            binding: ServerBinding::default(),
        }
    }

    /// Binds a default document and worker identity to this server.
    #[must_use]
    pub fn with_binding(mut self, binding: ServerBinding) -> Self {
        self.binding = binding;
        self
    }

    /// Returns the document/agent/thread binding configured on this server.
    #[must_use]
    pub fn binding(&self) -> &ServerBinding {
        &self.binding
    }

    /// Handles one JSON-RPC message. Notifications (no `id`) return `None`.
    #[must_use]
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id")?.clone();
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "archadev", "version": env!("CARGO_PKG_VERSION") },
            })),
            "ping" => Ok(json!({})),
            "tools/list" => self
                .backend
                .list_tools()
                .map(|tools| json!({ "tools": tools }))
                .map_err(|e| json!({ "code": -32000, "message": e })),
            "tools/call" => Ok(self.call(msg.get("params").unwrap_or(&Value::Null))),
            other => {
                Err(json!({ "code": -32601, "message": format!("method not found: {other}") }))
            }
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
        })
    }

    fn call(&self, params: &Value) -> Value {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        // `doc` is optional: explicit argument wins, then bound `--doc`/`ARCHA_DOC_ID`, else active document.
        let doc = args
            .get("doc")
            .or_else(|| args.get("document"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| self.binding.doc.clone());
        // Supply bound worker/thread identity as default `parentThreadId` for `delegate`.
        if name == "delegate"
            && let Some(ref tid) = self.binding.thread_id
            && let Some(obj) = args.as_object_mut()
            && obj
                .get("parentThreadId")
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
        {
            obj.insert("parentThreadId".to_owned(), Value::String(tid.clone()));
        }
        match self.backend.call_tool(doc.as_deref(), name, args) {
            Ok(v) => json!({ "content": format_content(name, v), "isError": false }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
        }
    }

    /// Serves newline-delimited JSON-RPC until `input` ends.
    pub fn serve(&self, input: impl BufRead, mut output: impl Write) -> Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(msg) => self.handle(&msg),
                Err(e) => Some(
                    json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } }),
                ),
            };
            if let Some(reply) = reply {
                writeln!(output, "{reply}")?;
                output.flush()?;
            }
        }
        Ok(())
    }
}

fn format_content(name: &str, v: Value) -> Vec<Value> {
    if name == "browser_screenshot"
        && let Some(data) = v.get("data").and_then(Value::as_str)
    {
        let bytes = v.get("bytes").and_then(Value::as_u64).unwrap_or(0);
        return vec![
            json!({ "type": "image", "data": data, "mimeType": "image/png" }),
            json!({ "type": "text", "text": format!("Screenshot ({bytes} bytes PNG)") }),
        ];
    }
    let text = match v {
        Value::String(s) => s,
        other => other.to_string(),
    };
    vec![json!({ "type": "text", "text": text })]
}

fn format_api_error(e: &archa_api::ApiError) -> String {
    if e.code() == "conflict" {
        format!("{e} (code: conflict, retryable)")
    } else {
        e.to_string()
    }
}

impl Backend {
    fn list_tools(&self) -> std::result::Result<Vec<Value>, String> {
        match self {
            Self::Direct(api) => serde_json::to_value(api.list_tools())
                .ok()
                .and_then(|v| v.as_array().cloned())
                .ok_or_else(|| "failed to serialize tools".to_owned()),
            Self::Auto(auto) => {
                let has_headless = auto
                    .headless
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_some();
                if let Some(tools) = try_pipe(
                    &auto.data_dir,
                    &auto.pipe,
                    !has_headless,
                    IpcClient::list_tools,
                )? {
                    return Ok(tools);
                }
                let api = open_headless(&auto.data_dir, &auto.headless)?;
                serde_json::to_value(api.list_tools())
                    .ok()
                    .and_then(|v| v.as_array().cloned())
                    .ok_or_else(|| "failed to serialize tools".to_owned())
            }
        }
    }

    fn call_tool(
        &self,
        doc: Option<&str>,
        name: &str,
        args: Value,
    ) -> std::result::Result<Value, String> {
        match self {
            Self::Direct(api) => api
                .call_tool(doc, name, args)
                .map_err(|e| format_api_error(&e)),
            Self::Auto(auto) => {
                let has_headless = auto
                    .headless
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_some();
                let outcome = try_pipe(&auto.data_dir, &auto.pipe, !has_headless, |client| {
                    client.call_tool(doc, name, args.clone())
                })?;
                if let Some(val) = outcome {
                    return Ok(val);
                }
                let api = open_headless(&auto.data_dir, &auto.headless)?;
                api.call_tool(doc, name, args)
                    .map_err(|e| format_api_error(&e))
            }
        }
    }
}

/// Calls `op` on the live desktop pipe if reachable. On transport failure (`ApiError::Ipc`), drops the stale client
/// and retries once; returns `Ok(None)` when no desktop is running so the caller falls back to headless mode.
fn try_pipe<T>(
    data_dir: &Path,
    pipe: &Mutex<Option<IpcClient>>,
    always_probe: bool,
    op: impl Fn(&IpcClient) -> archa_api::Result<T>,
) -> std::result::Result<Option<T>, String> {
    let mut guard = pipe.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.is_none() && (always_probe || discovery_path(data_dir).exists()) {
        *guard = IpcClient::connect_data_dir(data_dir).map_err(|e| e.to_string())?;
    }
    let Some(client) = guard.as_ref() else {
        return Ok(None);
    };
    match op(client) {
        Ok(val) => Ok(Some(val)),
        Err(ApiError::Ipc(_)) => {
            *guard = IpcClient::connect_data_dir(data_dir).map_err(|e| e.to_string())?;
            let Some(retry) = guard.as_ref() else {
                return Ok(None);
            };
            match op(retry) {
                Ok(val) => Ok(Some(val)),
                Err(ApiError::Ipc(_)) => {
                    *guard = None;
                    Ok(None)
                }
                Err(e) => Err(e.to_string()),
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

fn open_headless(
    data_dir: &Path,
    headless: &Mutex<Option<Arc<Api>>>,
) -> std::result::Result<Arc<Api>, String> {
    let mut guard = headless.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(api) = guard.as_ref() {
        return Ok(api.clone());
    }
    let api = Arc::new(Api::open_in_dir(data_dir).map_err(|e| e.to_string())?);
    *guard = Some(api.clone());
    Ok(api)
}

/// Serves MCP on this process's stdin/stdout until stdin closes using an explicit [`Api`].
pub fn serve_stdio(api: Api) -> Result<()> {
    use std::io::{stdin, stdout};
    McpServer::new(Arc::new(api)).serve(stdin().lock(), stdout().lock())
}

/// Serves MCP on stdin/stdout: proxies to the running desktop for `data_dir` (default: [`Api::default_data_dir`])
/// when available, or falls back to headless mode on the shared database.
pub fn serve_stdio_in_dir(data_dir: Option<&Path>) -> Result<()> {
    serve_stdio_in_dir_with_binding(data_dir, ServerBinding::default())
}

/// Like [`serve_stdio_in_dir`], but binds default document and worker identity for this MCP session.
pub fn serve_stdio_in_dir_with_binding(
    data_dir: Option<&Path>,
    binding: ServerBinding,
) -> Result<()> {
    use std::io::{stdin, stdout};
    let dir = match data_dir {
        Some(d) => d.to_path_buf(),
        None => Api::default_data_dir()?,
    };
    McpServer::in_data_dir(dir)
        .with_binding(binding)
        .serve(stdin().lock(), stdout().lock())
}
