use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::runtime::Runtime;

use super::{DiscoveryInfo, discovery_path, endpoint_for_dir};
use crate::{ApiError, Result};

const READ_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(windows)]
type Stream = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(not(windows))]
type Stream = tokio::net::UnixStream;

struct Conn {
    rt: Runtime,
    reader: BufReader<tokio::io::ReadHalf<Stream>>,
    writer: tokio::io::WriteHalf<Stream>,
}

/// Synchronous client over the local IPC endpoint (Windows named pipe / Unix domain socket).
pub struct IpcClient {
    conn: Mutex<Conn>,
    next_id: AtomicU64,
    endpoint: String,
}

impl IpcClient {
    /// Connects to the running desktop instance for `data_dir`, or returns `Ok(None)` if no desktop is listening.
    pub fn connect_data_dir(data_dir: &Path) -> Result<Option<Self>> {
        let discovery = discovery_path(data_dir);
        if let Ok(text) = std::fs::read_to_string(&discovery)
            && let Ok(info) = serde_json::from_str::<DiscoveryInfo>(&text)
            && let Some(client) = Self::try_connect(&info.endpoint)?
        {
            return Ok(Some(client));
        }
        Self::try_connect(&endpoint_for_dir(data_dir))
    }

    /// Connects to an explicit endpoint, failing with [`ApiError::Ipc`] if unreachable.
    pub fn connect(endpoint: &str) -> Result<Self> {
        Self::try_connect(endpoint)?.ok_or_else(|| {
            ApiError::Ipc(format!("desktop IPC endpoint is not reachable: {endpoint}"))
        })
    }

    /// Connects if the endpoint is listening; returns `Ok(None)` when absent / connection refused.
    pub fn try_connect(endpoint: &str) -> Result<Option<Self>> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| ApiError::Ipc(format!("tokio runtime: {e}")))?;

        let stream = rt.block_on(open_stream(endpoint))?;
        let Some(stream) = stream else {
            return Ok(None);
        };
        let (read_half, writer) = tokio::io::split(stream);
        Ok(Some(Self {
            conn: Mutex::new(Conn {
                rt,
                reader: BufReader::new(read_half),
                writer,
            }),
            next_id: AtomicU64::new(1),
            endpoint: endpoint.to_owned(),
        }))
    }

    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn ping(&self) -> Result<()> {
        let _ = self.request("ping", &Value::Null)?;
        Ok(())
    }

    /// Lists tools advertised by the running desktop's `Api` (including `browser_*` when available).
    pub fn list_tools(&self) -> Result<Vec<Value>> {
        let res = self.request("tools/list", &Value::Null)?;
        let tools = res
            .get("tools")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| ApiError::Ipc("malformed tools/list response".into()))?;
        Ok(tools)
    }

    /// Invokes a tool on the running desktop's `Api`.
    pub fn call_tool(&self, doc: Option<&str>, name: &str, mut arguments: Value) -> Result<Value> {
        if let Some(doc_ref) = doc
            && let Some(obj) = arguments.as_object_mut()
        {
            obj.entry("doc").or_insert_with(|| json!(doc_ref));
        }
        // The agent run this MCP server belongs to (set by the desktop when it launches the CLI), so
        // the desktop can show the change under the right agent's cursor.
        let origin = std::env::var("ARCHA_RUN_ID")
            .ok()
            .filter(|s| !s.trim().is_empty());
        self.request(
            "tools/call",
            &json!({ "name": name, "arguments": arguments, "origin": origin }),
        )
    }

    pub fn request(&self, method: &str, params: &Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let mut line_out = msg.to_string().into_bytes();
        line_out.push(b'\n');

        let mut guard = self
            .conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Conn { rt, reader, writer } = &mut *guard;

        let mut reply_line = String::new();
        rt.block_on(async {
            writer
                .write_all(&line_out)
                .await
                .map_err(|e| ApiError::Ipc(format!("write failed: {e}")))?;
            writer
                .flush()
                .await
                .map_err(|e| ApiError::Ipc(format!("flush failed: {e}")))?;
            let n = tokio::time::timeout(READ_TIMEOUT, reader.read_line(&mut reply_line))
                .await
                .map_err(|_| ApiError::Ipc("timed out waiting for desktop IPC reply".into()))?
                .map_err(|e| ApiError::Ipc(format!("read failed: {e}")))?;
            if n == 0 {
                return Err(ApiError::Ipc("desktop IPC closed the connection".into()));
            }
            Ok(())
        })?;

        let reply: Value = serde_json::from_str(&reply_line)
            .map_err(|e| ApiError::Ipc(format!("malformed IPC reply: {e}")))?;
        if let Some(err) = reply.get("error") {
            return Err(decode_rpc_error(err));
        }
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn decode_rpc_error(err: &Value) -> ApiError {
    let msg = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("IPC error")
        .to_owned();
    let api_code = err
        .get("data")
        .and_then(|d| d.get("apiCode"))
        .and_then(Value::as_str);
    match api_code {
        Some("not_found") => ApiError::NotFound(msg),
        Some("ambiguous") => ApiError::Ambiguous(msg),
        Some("conflict") => ApiError::Conflict(msg),
        Some("unsupported") => ApiError::Unsupported(msg),
        Some(code) => ApiError::Remote {
            code: code.to_owned(),
            message: msg,
        },
        None => ApiError::Remote {
            code: "rpc".to_owned(),
            message: msg,
        },
    }
}

#[cfg(windows)]
async fn open_stream(endpoint: &str) -> Result<Option<Stream>> {
    use std::time::Duration;
    use tokio::net::windows::named_pipe::ClientOptions;

    const ERROR_PIPE_BUSY: i32 = 231;
    for _ in 0..20 {
        match ClientOptions::new().open(endpoint) {
            Ok(client) => return Ok(Some(client)),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(ApiError::Ipc(format!(
                    "permission denied opening pipe {endpoint}: {e}"
                )));
            }
            Err(e) => return Err(ApiError::Ipc(format!("open pipe {endpoint}: {e}"))),
        }
    }
    Err(ApiError::Ipc(format!(
        "timed out waiting for busy pipe {endpoint}"
    )))
}

#[cfg(not(windows))]
async fn open_stream(endpoint: &str) -> Result<Option<Stream>> {
    match tokio::net::UnixStream::connect(endpoint).await {
        Ok(stream) => Ok(Some(stream)),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(ApiError::Ipc(format!("connect {endpoint}: {e}"))),
    }
}
