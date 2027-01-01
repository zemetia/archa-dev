use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

use super::{DiscoveryInfo, acl, discovery_path, endpoint_for_dir};
use crate::{Api, ApiError, Result};

/// Maximum accepted JSON-RPC request line size over local IPC (16 MiB).
const MAX_RPC_LINE_BYTES: usize = 16 * 1024 * 1024;

/// Callback fired when a mutating IPC/MCP call changes or opens a document in the live workspace.
/// Arguments: the document id, and the id of the agent run that made the call (when it said so).
pub type DocumentChangedNotifier = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;
/// Borrowed form of [`DocumentChangedNotifier`] for call sites that do not need ownership.
type DocumentChangedRef<'a> = &'a (dyn Fn(&str, Option<&str>) + Send + Sync);

/// Callback fired when the number of connected local IPC clients changes.
pub type ClientsChangedNotifier = Arc<dyn Fn(usize) + Send + Sync>;

/// Background local IPC server exposing an [`Api`] instance over a per-user Windows named pipe (or Unix socket).
pub struct IpcServer {
    endpoint: String,
    discovery: Option<PathBuf>,
    pid: u32,
    acl_verified: bool,
    active_clients: Arc<AtomicUsize>,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl IpcServer {
    /// Starts the local IPC endpoint for `data_dir` and writes `<data_dir>/runtime/desktop.json`.
    pub fn start_in_dir(api: Arc<Api>, data_dir: &Path) -> Result<Self> {
        let endpoint = endpoint_for_dir(data_dir);
        let discovery = discovery_path(data_dir);
        Self::start_at_with_notifier(api, endpoint, Some(discovery), None)
    }

    /// Starts the local IPC endpoint for `data_dir` and invokes `on_change` with the document id after mutations.
    pub fn start_in_dir_with_notifier(
        api: Arc<Api>,
        data_dir: &Path,
        on_change: impl Fn(&str, Option<&str>) + Send + Sync + 'static,
    ) -> Result<Self> {
        let endpoint = endpoint_for_dir(data_dir);
        let discovery = discovery_path(data_dir);
        Self::start_at_with_notifiers(
            api,
            endpoint,
            Some(discovery),
            Some(Arc::new(on_change)),
            None,
        )
    }

    /// Starts the local IPC endpoint for `data_dir` with callbacks for document mutations and client count changes.
    pub fn start_in_dir_with_notifiers(
        api: Arc<Api>,
        data_dir: &Path,
        on_change: impl Fn(&str, Option<&str>) + Send + Sync + 'static,
        on_clients: impl Fn(usize) + Send + Sync + 'static,
    ) -> Result<Self> {
        let endpoint = endpoint_for_dir(data_dir);
        let discovery = discovery_path(data_dir);
        Self::start_at_with_notifiers(
            api,
            endpoint,
            Some(discovery),
            Some(Arc::new(on_change)),
            Some(Arc::new(on_clients)),
        )
    }

    /// Starts the IPC server at an explicit endpoint (used by tests to avoid colliding with a live desktop).
    pub fn start_at(api: Arc<Api>, endpoint: String, discovery: Option<PathBuf>) -> Result<Self> {
        Self::start_at_with_notifiers(api, endpoint, discovery, None, None)
    }

    /// Starts the IPC server at an explicit endpoint with an optional document-changed callback.
    pub fn start_at_with_notifier(
        api: Arc<Api>,
        endpoint: String,
        discovery: Option<PathBuf>,
        on_change: Option<DocumentChangedNotifier>,
    ) -> Result<Self> {
        Self::start_at_with_notifiers(api, endpoint, discovery, on_change, None)
    }

    /// Starts the IPC server at an explicit endpoint with optional document and client-count callbacks.
    pub fn start_at_with_notifiers(
        api: Arc<Api>,
        endpoint: String,
        discovery: Option<PathBuf>,
        on_change: Option<DocumentChangedNotifier>,
        on_clients: Option<ClientsChangedNotifier>,
    ) -> Result<Self> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<bool>>(1);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let endpoint_clone = endpoint.clone();
        let discovery_clone = discovery.clone();
        let active_clients = Arc::new(AtomicUsize::new(0));
        let active_clients_clone = active_clients.clone();

        let thread = std::thread::Builder::new()
            .name("archa-ipc".to_owned())
            .spawn(move || {
                run_server(
                    api,
                    &endpoint_clone,
                    discovery_clone.as_deref(),
                    on_change,
                    on_clients,
                    active_clients_clone,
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
            active_clients,
            shutdown: Some(shutdown_tx),
            thread: Some(thread),
        })
    }

    /// Number of local IPC clients currently connected.
    #[must_use]
    pub fn connected_clients(&self) -> usize {
        self.active_clients.load(Ordering::Relaxed)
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

struct ClientGuard {
    count: Arc<AtomicUsize>,
    on_clients: Option<ClientsChangedNotifier>,
}

impl ClientGuard {
    fn enter(count: Arc<AtomicUsize>, on_clients: Option<ClientsChangedNotifier>) -> Self {
        let next = count.fetch_add(1, Ordering::AcqRel) + 1;
        if let Some(cb) = &on_clients {
            cb(next);
        }
        Self { count, on_clients }
    }
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        let prev = self.count.fetch_sub(1, Ordering::AcqRel);
        if let Some(cb) = &self.on_clients {
            cb(prev.saturating_sub(1));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_server(
    api: Arc<Api>,
    endpoint: &str,
    discovery: Option<&Path>,
    on_change: Option<DocumentChangedNotifier>,
    on_clients: Option<ClientsChangedNotifier>,
    active_clients: Arc<AtomicUsize>,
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
        if let Err(e) = accept_loop(
            api,
            endpoint,
            discovery,
            on_change,
            on_clients,
            active_clients,
            &ready_tx,
            shutdown_rx,
        )
        .await
        {
            tracing::warn!(error = %e, endpoint, "IPC server stopped with error");
        }
    });
}

#[cfg(windows)]
fn bind_restricted_pipe(
    endpoint: &str,
    first: bool,
) -> Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    let server = bind_pipe(endpoint, first)?;
    acl::restrict_pipe(&server)?;
    let acl_ok = acl::pipe_allows_current_user_only(&server)?;
    if !acl_ok {
        return Err(ApiError::Ipc(
            "named pipe DACL still grants access to broad groups after restriction".into(),
        ));
    }
    Ok(server)
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
async fn accept_loop(
    api: Arc<Api>,
    endpoint: &str,
    discovery: Option<&Path>,
    on_change: Option<DocumentChangedNotifier>,
    on_clients: Option<ClientsChangedNotifier>,
    active_clients: Arc<AtomicUsize>,
    ready_tx: &mpsc::SyncSender<Result<bool>>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> Result<()> {
    let mut current = match bind_restricted_pipe(endpoint, true) {
        Ok(s) => s,
        Err(e) => {
            let _ = ready_tx.send(Err(e));
            return Ok(());
        }
    };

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
            res = current.connect() => {
                if let Err(e) = res {
                    tracing::warn!(error = %e, "named pipe connect failed; replacing instance");
                    current = bind_restricted_pipe(endpoint, false)?;
                    continue;
                }
                let connected = current;
                current = match bind_restricted_pipe(endpoint, false) {
                    Ok(next) => next,
                    Err(e) => {
                        let api_clone = api.clone();
                        let on_change_clone = on_change.clone();
                        let on_clients_clone = on_clients.clone();
                        let active_clone = active_clients.clone();
                        tokio::spawn(async move {
                            handle_stream(connected, api_clone, on_change_clone, on_clients_clone, active_clone).await;
                        });
                        return Err(e);
                    }
                };
                let api_clone = api.clone();
                let on_change_clone = on_change.clone();
                let on_clients_clone = on_clients.clone();
                let active_clone = active_clients.clone();
                tokio::spawn(async move {
                    handle_stream(connected, api_clone, on_change_clone, on_clients_clone, active_clone).await;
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
#[allow(clippy::too_many_arguments)]
async fn accept_loop(
    api: Arc<Api>,
    endpoint: &str,
    discovery: Option<&Path>,
    on_change: Option<DocumentChangedNotifier>,
    on_clients: Option<ClientsChangedNotifier>,
    active_clients: Arc<AtomicUsize>,
    ready_tx: &mpsc::SyncSender<Result<bool>>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> Result<()> {
    let sock_path = Path::new(endpoint);
    if let Some(parent) = sock_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            let _ = ready_tx.send(Err(ApiError::Ipc(format!("create socket dir: {e}"))));
            return Ok(());
        }
        // Restrict the parent directory to owner-only before binding the socket to eliminate the bind/chmod race.
        if let Err(e) = acl::restrict_dir(parent) {
            let _ = ready_tx.send(Err(e));
            return Ok(());
        }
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
        let _ = std::fs::remove_file(sock_path);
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
                        let on_change_clone = on_change.clone();
                        let on_clients_clone = on_clients.clone();
                        let active_clone = active_clients.clone();
                        tokio::spawn(async move {
                            handle_stream(stream, api_clone, on_change_clone, on_clients_clone, active_clone).await;
                        });
                    }
                    Err(e) => tracing::warn!(error = %e, "unix accept failed"),
                }
            }
        }
    }
    Ok(())
}

async fn read_bounded_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(None);
            }
            break;
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            if buf.len().saturating_add(pos) > max_bytes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "request line exceeds maximum size",
                ));
            }
            buf.extend_from_slice(&available[..pos]);
            reader.consume(pos + 1);
            break;
        }
        let len = available.len();
        if buf.len().saturating_add(len) > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "request line exceeds maximum size",
            ));
        }
        buf.extend_from_slice(available);
        reader.consume(len);
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

async fn handle_stream<S>(
    stream: S,
    api: Arc<Api>,
    on_change: Option<DocumentChangedNotifier>,
    on_clients: Option<ClientsChangedNotifier>,
    active_clients: Arc<AtomicUsize>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let _guard = ClientGuard::enter(active_clients, on_clients);
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    loop {
        let line = match read_bounded_line(&mut reader, MAX_RPC_LINE_BYTES).await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(e) => {
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32600, "message": e.to_string() }
                });
                let mut bytes = reply.to_string().into_bytes();
                bytes.push(b'\n');
                let _ = writer.write_all(&bytes).await;
                let _ = writer.flush().await;
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => dispatch(api.clone(), on_change.clone(), msg).await,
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

async fn dispatch(
    api: Arc<Api>,
    on_change: Option<DocumentChangedNotifier>,
    msg: Value,
) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    let outcome = tokio::task::spawn_blocking(move || {
        execute_method(&api, &method, &params, on_change.as_deref())
    })
    .await;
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

fn execute_method(
    api: &Api,
    method: &str,
    params: &Value,
    on_change: Option<DocumentChangedRef<'_>>,
) -> std::result::Result<Value, Value> {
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
            let origin = params.get("origin").and_then(Value::as_str);
            let result = api
                .call_tool(doc.as_deref(), &name, args)
                .map_err(|e| api_error_json(&e))?;
            if let Some(notify) = on_change
                && matches!(
                    name.as_str(),
                    "new_document"
                        | "open_document"
                        | "save_document"
                        | "build"
                        | "create_node"
                        | "update_node"
                        | "move_node"
                        | "delete_node"
                        | "duplicate_node"
                        | "undo"
                        | "redo"
                )
            {
                let target = if matches!(name.as_str(), "new_document" | "open_document") {
                    None
                } else {
                    doc.as_deref()
                };
                if let Ok(changed_id) = api.resolve_document(target) {
                    notify(changed_id.as_str(), origin);
                }
            }
            // The desktop tells the studio by the `video:<id>` pseudo document id.
            if let Some(notify) = on_change
                && crate::video::tools::changes_studio(&name)
                && let Some(video_id) = result.get("id").and_then(Value::as_str)
            {
                notify(&format!("video:{video_id}"), origin);
            }
            Ok(result)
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
            let opened = api.open_document(path).map_err(|e| api_error_json(&e))?;
            if let Some(notify) = on_change {
                notify(opened.summary.id.as_str(), None);
            }
            serde_json::to_value(opened)
                .map_err(ApiError::from)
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
