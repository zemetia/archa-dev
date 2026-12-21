use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

use super::{DiscoveryInfo, acl, discovery_path, endpoint_for_dir};
use crate::{Api, ApiError, Result};

/// Background local IPC server exposing an [`Api`] instance over a per-user Windows named pipe (or Unix socket).
pub struct IpcServer {
    endpoint: String,
    discovery: Option<PathBuf>,
    pid: u32,
    acl_verified: bool,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl IpcServer {
    /// Starts the local IPC endpoint for `data_dir` and writes `<data_dir>/runtime/desktop.json`.
    pub fn start_in_dir(api: Arc<Api>, data_dir: &Path) -> Result<Self> {
        let endpoint = endpoint_for_dir(data_dir);
        let discovery = discovery_path(data_dir);
        Self::start_at(api, endpoint, Some(discovery))
    }

    /// Starts the IPC server at an explicit endpoint (used by tests to avoid colliding with a live desktop).
    pub fn start_at(api: Arc<Api>, endpoint: String, discovery: Option<PathBuf>) -> Result<Self> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<bool>>(1);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let endpoint_clone = endpoint.clone();
        let discovery_clone = discovery.clone();

        let thread = std::thread::Builder::new()
            .name("archa-ipc".to_owned())
            .spawn(move || {
                run_server(
                    api,
                    &endpoint_clone,
                    discovery_clone.as_deref(),
                    ready_tx,
                    shutdown_rx,
                );
            })
            .map_err(|e| ApiError::Ipc(format!("failed to spawn IPC thread: {e}")))?;

        let acl_verified = ready_rx
            .recv()
            .map_err(|_| ApiError::Ipc("IPC server exited before becoming ready".into()))??;

        Ok(Self {
            endpoint,
            discovery,
            pid: std::process::id(),
            acl_verified,
            shutdown: Some(shutdown_tx),
            thread: Some(thread),
        })
    }

    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// On Windows, true when the pipe DACL was verified to exclude `Everyone` and `Anonymous`.
    #[must_use]
    pub const fn acl_verified(&self) -> bool {
        self.acl_verified
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        if let Some(path) = &self.discovery {
            remove_own_discovery(path, self.pid, &self.endpoint);
        }
        #[cfg(not(windows))]
        {
            let _ = std::fs::remove_file(&self.endpoint);
        }
    }
}

fn run_server(
    api: Arc<Api>,
    endpoint: &str,
    discovery: Option<&Path>,
    ready_tx: mpsc::SyncSender<Result<bool>>,
    shutdown_rx: oneshot::Receiver<()>,
) {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let _ = ready_tx.send(Err(ApiError::Ipc(format!("tokio runtime: {e}"))));
            return;
        }
    };

    rt.block_on(async move {
        if let Err(e) = accept_loop(api, endpoint, discovery, &ready_tx, shutdown_rx).await {
            tracing::warn!(error = %e, endpoint, "IPC server stopped with error");
        }
    });
}

#[cfg(windows)]
async fn accept_loop(
    api: Arc<Api>,
    endpoint: &str,
    discovery: Option<&Path>,
    ready_tx: &mpsc::SyncSender<Result<bool>>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> Result<()> {
    let mut current = match bind_pipe(endpoint, true) {
        Ok(s) => s,
        Err(e) => {
            let _ = ready_tx.send(Err(e));
            return Ok(());
        }
    };
    if let Err(e) = acl::restrict_pipe(&current) {
        let _ = ready_tx.send(Err(e));
        return Ok(());
    }
    let acl_ok = acl::pipe_allows_current_user_only(&current).unwrap_or(false);

    if let Some(path) = discovery
        && let Err(e) = write_discovery(path, endpoint)
    {
        let _ = ready_tx.send(Err(e));
        return Ok(());
    }
    let _ = ready_tx.send(Ok(acl_ok));

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            res = current.connect() => {
                if let Err(e) = res {
                    tracing::warn!(error = %e, "named pipe connect failed");
                    continue;
                }
                let connected = current;
                current = match bind_pipe(endpoint, false) {
                    Ok(next) => next,
                    Err(e) => {
                        let api_clone = api.clone();
                        tokio::spawn(async move {
                            handle_stream(connected, api_clone).await;
                        });
                        return Err(e);
                    }
                };
                if let Err(e) = acl::restrict_pipe(&current) {
                    tracing::warn!(error = %e, "failed to tighten pipe ACL");
                }
                let api_clone = api.clone();
                tokio::spawn(async move {
                    handle_stream(connected, api_clone).await;
                });
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn bind_pipe(
    endpoint: &str,
    first: bool,
) -> Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut opts = ServerOptions::new();
    opts.first_pipe_instance(first)
        .reject_remote_clients(true)
        .access_inbound(true)
        .access_outbound(true)
        .write_dac(true);
    opts.create(endpoint)
        .map_err(|e| ApiError::Ipc(format!("create named pipe {endpoint}: {e}")))
}

#[cfg(not(windows))]
async fn accept_loop(
    api: Arc<Api>,
    endpoint: &str,
    discovery: Option<&Path>,
    ready_tx: &mpsc::SyncSender<Result<bool>>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> Result<()> {
    let sock_path = Path::new(endpoint);
    if let Some(parent) = sock_path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        let _ = ready_tx.send(Err(ApiError::Ipc(format!("create socket dir: {e}"))));
        return Ok(());
    }
    let _ = std::fs::remove_file(sock_path);
    let listener = match tokio::net::UnixListener::bind(sock_path) {
        Ok(l) => l,
        Err(e) => {
            let _ = ready_tx.send(Err(ApiError::Ipc(format!("bind {endpoint}: {e}"))));
            return Ok(());
        }
    };
    if let Err(e) = acl::restrict_socket(sock_path) {
        let _ = ready_tx.send(Err(e));
        return Ok(());
    }
    if let Some(path) = discovery
        && let Err(e) = write_discovery(path, endpoint)
    {
        let _ = ready_tx.send(Err(e));
        return Ok(());
    }
    let _ = ready_tx.send(Ok(true));

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            res = listener.accept() => {
                match res {
                    Ok((stream, _)) => {
                        let api_clone = api.clone();
                        tokio::spawn(async move {
                            handle_stream(stream, api_clone).await;
                        });
                    }
                    Err(e) => tracing::warn!(error = %e, "unix accept failed"),
                }
            }
        }
    }
    Ok(())
}

async fn handle_stream<S>(stream: S, api: Arc<Api>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => dispatch(api.clone(), msg).await,
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": e.to_string() }
            })),
        };
        if let Some(reply) = reply {
            let mut bytes = reply.to_string().into_bytes();
            bytes.push(b'\n');
            if writer.write_all(&bytes).await.is_err() || writer.flush().await.is_err() {
                break;
            }
        }
    }
}

async fn dispatch(api: Arc<Api>, msg: Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    let outcome = tokio::task::spawn_blocking(move || execute_method(&api, &method, &params)).await;
    let reply = match outcome {
        Ok(Ok(result)) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Ok(Err(err)) => json!({ "jsonrpc": "2.0", "id": id, "error": err }),
        Err(e) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32603, "message": format!("worker task failed: {e}") }
        }),
    };
    Some(reply)
}

fn execute_method(api: &Api, method: &str, params: &Value) -> std::result::Result<Value, Value> {
    match method {
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": api.list_tools() })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let doc = args
                .get("doc")
                .or_else(|| args.get("document"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            api.call_tool(doc.as_deref(), &name, args)
                .map_err(|e| api_error_json(&e))
        }
        "documents/list" => api
            .list_documents()
            .and_then(|docs| serde_json::to_value(docs).map_err(ApiError::from))
            .map_err(|e| api_error_json(&e)),
        "documents/open" => {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default();
            api.open_document(path)
                .and_then(|opened| serde_json::to_value(opened).map_err(ApiError::from))
                .map_err(|e| api_error_json(&e))
        }
        "documents/get_state" => {
            let doc = params.get("doc").and_then(Value::as_str);
            api.get_state(doc)
                .and_then(|state| serde_json::to_value(state).map_err(ApiError::from))
                .map_err(|e| api_error_json(&e))
        }
        other => Err(json!({ "code": -32601, "message": format!("method not found: {other}") })),
    }
}

fn api_error_json(e: &ApiError) -> Value {
    json!({
        "code": -32000,
        "message": e.to_string(),
        "data": { "apiCode": e.code() }
    })
}

fn write_discovery(path: &Path, endpoint: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| ApiError::Ipc(format!("create runtime dir: {e}")))?;
    }
    let info = DiscoveryInfo {
        pid: std::process::id(),
        endpoint: endpoint.to_owned(),
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX)),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(&info)?;
    std::fs::write(&tmp, body).map_err(|e| ApiError::Ipc(format!("write discovery: {e}")))?;
    std::fs::rename(&tmp, path).map_err(|e| ApiError::Ipc(format!("rename discovery: {e}")))?;
    Ok(())
}

fn remove_own_discovery(path: &Path, pid: u32, endpoint: &str) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(info) = serde_json::from_str::<DiscoveryInfo>(&text) else {
        return;
    };
    if info.pid == pid && info.endpoint == endpoint {
        let _ = std::fs::remove_file(path);
    }
}
