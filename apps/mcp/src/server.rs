use std::io::{BufRead, Write};
use std::sync::Arc;

use archa_api::{Api, Id};
use serde_json::{Value, json};

use crate::Result;

const PROTOCOL_VERSION: &str = "2025-06-18";

pub struct McpServer {
    api: Arc<Api>,
}

impl McpServer {
    #[must_use]
    pub fn new(api: Arc<Api>) -> Self {
        Self { api }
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
            "tools/list" => Ok(json!({ "tools": self.api.list_tools() })),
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
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        // `document` is required only by document-scoped tools; the API reports a missing one.
        let doc = args.get("document").and_then(Value::as_str).map(Id::parse);
        let outcome = match doc {
            Some(Err(e)) => Err(e.to_string()),
            Some(Ok(id)) => self
                .api
                .call_tool(Some(&id), name, args)
                .map_err(|e| e.to_string()),
            None => self
                .api
                .call_tool(None, name, args)
                .map_err(|e| e.to_string()),
        };
        match outcome {
            Ok(v) => {
                json!({ "content": [{ "type": "text", "text": v.to_string() }], "isError": false })
            }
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

/// Serves MCP on this process's stdin/stdout until stdin closes. Shared by the `archa-mcp` binary and `archa mcp serve`.
pub fn serve_stdio(api: Api) -> Result<()> {
    use std::io::{stdin, stdout};
    McpServer::new(Arc::new(api)).serve(stdin().lock(), stdout().lock())
}
