//! OS keyring access for Antigravity's Google login.
//!
//! `agy` 1.6.5 stores its unified OAuth credential under service `"gemini"`, account
//! `"antigravity-unified"` (Windows Credential Manager target `gemini:antigravity-unified`).
//! Older builds used `"gemini"` / `"antigravity"`. We check known targets in priority order
//! and also enumerate `gemini:*` targets on Windows so future target renames are detected
//! automatically by before/after diffing.
//!
//! Zero `unsafe`: on Windows we call `powershell.exe` with a constant P/Invoke script and pass
//! all data through environment variables (never argv, never logged).

use std::io::Write;
use std::process::{Command, Stdio};

use base64::Engine as _;

/// Service name used by `agy` in the OS keyring.
pub const SERVICE: &str = "gemini";
/// Current account name used by `agy` 1.6.5 in the OS keyring.
pub const ACCOUNT_UNIFIED: &str = "antigravity-unified";
/// Legacy account name used by older `agy` versions.
pub const ACCOUNT_LEGACY: &str = "antigravity";

/// Known `(service, account)` targets checked in priority order.
pub const KNOWN_TARGETS: [(&str, &str); 2] =
    [(SERVICE, ACCOUNT_UNIFIED), (SERVICE, ACCOUNT_LEGACY)];

/// Default target name on Windows (`gemini:antigravity-unified`).
#[must_use]
pub fn default_target_name() -> String {
    format!("{SERVICE}:{ACCOUNT_UNIFIED}")
}

/// Non-secret metadata for one OS keyring entry (safe for diagnostics and before/after diffs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyringTargetMeta {
    pub target: String,
    pub user: String,
    pub cred_type: u32,
    pub persist: u32,
    pub blob_len: usize,
}

/// Full keyring entry including its raw credential blob (NEVER log `blob`).
#[derive(Clone, PartialEq, Eq)]
pub struct KeyringEntry {
    pub target: String,
    pub user: String,
    pub blob: Vec<u8>,
}

impl std::fmt::Debug for KeyringEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringEntry")
            .field("target", &self.target)
            .field("user", &self.user)
            .field("blob_len", &self.blob.len())
            .finish()
    }
}

#[cfg(windows)]
const WIN_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ArchaCred {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct CREDENTIAL {
    public uint Flags;
    public uint Type;
    public string TargetName;
    public string Comment;
    public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;
    public uint CredentialBlobSize;
    public IntPtr CredentialBlob;
    public uint Persist;
    public uint AttributeCount;
    public IntPtr Attributes;
    public string TargetAlias;
    public string UserName;
  }
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredReadW(string t, uint type, uint f, out IntPtr c);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredWriteW(ref CREDENTIAL c, uint f);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredDeleteW(string t, uint type, uint f);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredEnumerateW(string filter, uint flags, out int count, out IntPtr pCredentials);
  [DllImport("advapi32.dll")] static extern void CredFree(IntPtr c);

  public static string Read(string t) {
    IntPtr p;
    if (!CredReadW(t, 1, 0, out p)) {
      int err = Marshal.GetLastWin32Error();
      if (err == 1168) return "NONE";
      throw new Exception("CredRead failed: " + err);
    }
    try {
      var c = (CREDENTIAL)Marshal.PtrToStructure(p, typeof(CREDENTIAL));
      var b = new byte[c.CredentialBlobSize];
      Marshal.Copy(c.CredentialBlob, b, 0, b.Length);
      return (c.UserName ?? "") + "\t" + Convert.ToBase64String(b);
    } finally {
      CredFree(p);
    }
  }

  public static void Write(string t, string user, string b64) {
    var b = Convert.FromBase64String(b64);
    var mem = Marshal.AllocHGlobal(b.Length);
    try {
      Marshal.Copy(b, 0, mem, b.Length);
      var c = new CREDENTIAL { Type = 1, TargetName = t, CredentialBlobSize = (uint)b.Length, CredentialBlob = mem, Persist = 2, UserName = user };
      if (!CredWriteW(ref c, 0)) throw new Exception("CredWrite failed: " + Marshal.GetLastWin32Error());
    } finally {
      Marshal.FreeHGlobal(mem);
    }
  }

  public static void Delete(string t) {
    if (!CredDeleteW(t, 1, 0) && Marshal.GetLastWin32Error() != 1168) {
      throw new Exception("CredDelete failed: " + Marshal.GetLastWin32Error());
    }
  }

  public static string List(string filter) {
    int count = 0;
    IntPtr ptr = IntPtr.Zero;
    if (!CredEnumerateW(string.IsNullOrEmpty(filter) ? null : filter, 0, out count, out ptr)) {
      int err = Marshal.GetLastWin32Error();
      if (err == 1168) return "";
      throw new Exception("CredEnumerate failed: " + err);
    }
    try {
      var lines = new List<string>();
      for (int i = 0; i < count; i++) {
        IntPtr itemPtr = Marshal.ReadIntPtr(ptr, i * IntPtr.Size);
        var c = (CREDENTIAL)Marshal.PtrToStructure(itemPtr, typeof(CREDENTIAL));
        lines.Add((c.TargetName ?? "") + "\t" + (c.UserName ?? "") + "\t" + c.Type + "\t" + c.Persist + "\t" + c.CredentialBlobSize);
      }
      return string.Join("\n", lines);
    } finally {
      CredFree(ptr);
    }
  }
}
'@
$t = $env:ARCHA_CRED_TARGET
switch ($env:ARCHA_CRED_OP) {
  'read' { [Console]::Out.Write([ArchaCred]::Read($t)) }
  'write' { [ArchaCred]::Write($t, $env:ARCHA_CRED_USER, $env:ARCHA_CRED_B64); [Console]::Out.Write('OK') }
  'delete' { [ArchaCred]::Delete($t); [Console]::Out.Write('OK') }
  'list' { [Console]::Out.Write([ArchaCred]::List($env:ARCHA_CRED_FILTER)) }
}
"#;

/// Trait allowing unit tests to fake OS keyring operations without touching the user's machine.
pub trait KeyringBackend: Send + Sync {
    /// Reads the current `agy` keyring entry, or `None` when not signed in.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring cannot be accessed.
    fn read(&self) -> Result<Option<Vec<u8>>, String>;

    /// Reads the current `agy` keyring entry along with its target name and user.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring cannot be accessed.
    fn read_entry(&self) -> Result<Option<KeyringEntry>, String> {
        Ok(self.read()?.map(|blob| KeyringEntry {
            target: default_target_name(),
            user: ACCOUNT_UNIFIED.to_owned(),
            blob,
        }))
    }

    /// Reads a specific target name (used when diffing reveals a renamed target).
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring cannot be accessed.
    fn read_target(&self, target: &str) -> Result<Option<KeyringEntry>, String> {
        let _ = target;
        self.read_entry()
    }

    /// Lists non-secret metadata for matching keyring entries (for diffing & diagnostics).
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring cannot be enumerated.
    fn list_targets(&self) -> Result<Vec<KeyringTargetMeta>, String> {
        Ok(Vec::new())
    }

    /// Writes a saved `agy` credential blob into the default OS keyring target.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring write fails.
    fn write(&self, blob: &[u8]) -> Result<(), String>;

    /// Writes a saved `agy` credential blob into a specific target/user entry.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring write fails.
    fn write_entry(&self, target: &str, user: &str, blob: &[u8]) -> Result<(), String> {
        let _ = (target, user);
        self.write(blob)
    }

    /// Removes the default `agy` keyring entry.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring delete fails.
    fn delete(&self) -> Result<(), String>;

    /// Removes a specific `agy` keyring target entry.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring delete fails.
    fn delete_target(&self, target: &str) -> Result<(), String> {
        let _ = target;
        self.delete()
    }
}

/// Real OS keyring backend (`Credential Manager` on Windows, `security` on macOS, `secret-tool` on Linux).
#[derive(Clone, Copy, Debug, Default)]
pub struct OsKeyring;

impl KeyringBackend for OsKeyring {
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.read_entry()?.map(|e| e.blob))
    }

    fn read_entry(&self) -> Result<Option<KeyringEntry>, String> {
        keyring_read_entry()
    }

    fn read_target(&self, target: &str) -> Result<Option<KeyringEntry>, String> {
        keyring_read_target(target)
    }

    fn list_targets(&self) -> Result<Vec<KeyringTargetMeta>, String> {
        keyring_list_targets()
    }

    fn write(&self, blob: &[u8]) -> Result<(), String> {
        keyring_write(blob)
    }

    fn write_entry(&self, target: &str, user: &str, blob: &[u8]) -> Result<(), String> {
        keyring_write_entry(target, user, blob)
    }

    fn delete(&self) -> Result<(), String> {
        keyring_delete()
    }

    fn delete_target(&self, target: &str) -> Result<(), String> {
        keyring_delete_target(target)
    }
}

/// Parses tab-separated metadata lines emitted by `ArchaCred::List`.
#[must_use]
pub fn parse_target_list(raw: &str) -> Vec<KeyringTargetMeta> {
    raw.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.split('\t');
            let target = parts.next()?.to_owned();
            let user = parts.next().unwrap_or_default().to_owned();
            let cred_type = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let persist = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let blob_len = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            Some(KeyringTargetMeta {
                target,
                user,
                cred_type,
                persist,
                blob_len,
            })
        })
        .collect()
}

/// Finds targets that are new or changed in size between `before` and `after`.
#[must_use]
pub fn diff_targets(
    before: &[KeyringTargetMeta],
    after: &[KeyringTargetMeta],
) -> Vec<KeyringTargetMeta> {
    after
        .iter()
        .filter(
            |entry| match before.iter().find(|b| b.target == entry.target) {
                None => true,
                Some(prev) => prev.blob_len != entry.blob_len || prev.user != entry.user,
            },
        )
        .cloned()
        .collect()
}

/// Returns `true` when a target name looks related to `gemini` or `antigravity`.
#[must_use]
pub fn is_agy_related_target(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    lower.contains("gemini") || lower.contains("antigravity") || lower.contains("agy")
}

fn run_cmd(
    bin: &str,
    args: &[&str],
    env: &[(&str, &str)],
    stdin: Option<&str>,
) -> Result<(i32, String, String), String> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to run {bin}: {e}"))?;
    if let (Some(mut pipe), Some(data)) = (child.stdin.take(), stdin) {
        let _ = pipe.write_all(data.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{bin} wait failed: {e}"))?;
    Ok((
        out.status.code().unwrap_or(1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

#[cfg(windows)]
fn encode_utf16_base64(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(windows)]
fn windows_op(
    op: &str,
    target: &str,
    user: &str,
    blob: Option<&[u8]>,
    filter: &str,
) -> Result<String, String> {
    let b64 = blob
        .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
        .unwrap_or_default();
    let encoded = encode_utf16_base64(WIN_SCRIPT);
    let (code, stdout, stderr) = run_cmd(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ],
        &[
            ("ARCHA_CRED_OP", op),
            ("ARCHA_CRED_TARGET", target),
            ("ARCHA_CRED_USER", user),
            ("ARCHA_CRED_B64", &b64),
            ("ARCHA_CRED_FILTER", filter),
        ],
        None,
    )?;
    if code != 0 {
        let detail = stderr
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("Credential Manager error");
        return Err(detail.to_owned());
    }
    Ok(stdout.trim().to_owned())
}

/// Lists non-secret metadata for `agy`-related Credential Manager entries.
///
/// # Errors
/// Returns an error when the OS keyring tool fails.
pub fn keyring_list_targets() -> Result<Vec<KeyringTargetMeta>, String> {
    #[cfg(windows)]
    {
        let raw = windows_op("list", "", "", None, "")?;
        Ok(parse_target_list(&raw)
            .into_iter()
            .filter(|m| is_agy_related_target(&m.target))
            .collect())
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

/// Reads a specific keyring target by full target name (Windows) or `service:account` (Unix).
///
/// # Errors
/// Returns an error when the OS keyring tool fails.
pub fn keyring_read_target(target: &str) -> Result<Option<KeyringEntry>, String> {
    #[cfg(windows)]
    {
        let out = windows_op("read", target, "", None, "")?;
        if out.is_empty() || out == "NONE" {
            return Ok(None);
        }
        let (user, b64) = out.split_once('\t').unwrap_or(("", out.as_str()));
        let blob = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("invalid keyring data: {e}"))?;
        Ok(Some(KeyringEntry {
            target: target.to_owned(),
            user: user.to_owned(),
            blob,
        }))
    }
    #[cfg(target_os = "macos")]
    {
        let (service, account) = target.split_once(':').unwrap_or((SERVICE, ACCOUNT_UNIFIED));
        let (code, stdout, _) = run_cmd(
            "security",
            &["find-generic-password", "-s", service, "-a", account, "-w"],
            &[],
            None,
        )?;
        let trimmed = stdout.trim();
        Ok((code == 0 && !trimmed.is_empty()).then(|| KeyringEntry {
            target: target.to_owned(),
            user: account.to_owned(),
            blob: trimmed.as_bytes().to_vec(),
        }))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let (service, account) = target.split_once(':').unwrap_or((SERVICE, ACCOUNT_UNIFIED));
        let (code, stdout, _) = run_cmd(
            "secret-tool",
            &["lookup", "service", service, "account", account],
            &[],
            None,
        )?;
        Ok((code == 0 && !stdout.is_empty()).then(|| KeyringEntry {
            target: target.to_owned(),
            user: account.to_owned(),
            blob: stdout.into_bytes(),
        }))
    }
}

/// Reads the host's `agy` keyring entry, trying `antigravity-unified` first, then legacy
/// `antigravity`, and finally any `gemini:*` / `antigravity*` target on Windows.
///
/// # Errors
/// Returns an error when the OS keyring tool fails.
pub fn keyring_read_entry() -> Result<Option<KeyringEntry>, String> {
    for (service, account) in KNOWN_TARGETS {
        let target = format!("{service}:{account}");
        if let Some(entry) = keyring_read_target(&target)? {
            return Ok(Some(entry));
        }
    }
    #[cfg(windows)]
    {
        for meta in keyring_list_targets()? {
            if let Some(entry) = keyring_read_target(&meta.target)? {
                return Ok(Some(entry));
            }
        }
    }
    Ok(None)
}

/// Writes `blob` to a specific keyring target and user entry.
///
/// # Errors
/// Returns an error when the blob is empty or the OS keyring write fails.
pub fn keyring_write_entry(target: &str, user: &str, blob: &[u8]) -> Result<(), String> {
    if blob.is_empty() {
        return Err("Empty agy credential".to_owned());
    }
    #[cfg(windows)]
    {
        let _ = windows_op("write", target, user, Some(blob), "")?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let _ = user;
        let (service, account) = target.split_once(':').unwrap_or((SERVICE, ACCOUNT_UNIFIED));
        let text = std::str::from_utf8(blob).map_err(|e| format!("invalid UTF-8 blob: {e}"))?;
        let (code, _, stderr) = run_cmd(
            "security",
            &[
                "add-generic-password",
                "-U",
                "-s",
                service,
                "-a",
                account,
                "-w",
                text,
            ],
            &[],
            None,
        )?;
        if code != 0 {
            return Err(stderr.trim().to_owned());
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = user;
        let (service, account) = target.split_once(':').unwrap_or((SERVICE, ACCOUNT_UNIFIED));
        let text = std::str::from_utf8(blob).map_err(|e| format!("invalid UTF-8 blob: {e}"))?;
        let (code, _, stderr) = run_cmd(
            "secret-tool",
            &[
                "store",
                "--label=antigravity",
                "service",
                service,
                "account",
                account,
            ],
            &[],
            Some(text),
        )?;
        if code != 0 {
            return Err(stderr.trim().to_owned());
        }
        Ok(())
    }
}

/// Writes `blob` to the default `agy` keyring entry (`gemini:antigravity-unified`).
///
/// # Errors
/// Returns an error when the blob is empty or the OS keyring write fails.
pub fn keyring_write(blob: &[u8]) -> Result<(), String> {
    keyring_write_entry(&default_target_name(), ACCOUNT_UNIFIED, blob)
}

/// Deletes a specific keyring target entry.
///
/// # Errors
/// Returns an error when the OS keyring delete fails.
pub fn keyring_delete_target(target: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let _ = windows_op("delete", target, "", None, "")?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let (service, account) = target.split_once(':').unwrap_or((SERVICE, ACCOUNT_UNIFIED));
        let _ = run_cmd(
            "security",
            &["delete-generic-password", "-s", service, "-a", account],
            &[],
            None,
        )?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let (service, account) = target.split_once(':').unwrap_or((SERVICE, ACCOUNT_UNIFIED));
        let _ = run_cmd(
            "secret-tool",
            &["clear", "service", service, "account", account],
            &[],
            None,
        )?;
        Ok(())
    }
}

/// Deletes the default `agy` keyring entry (`gemini:antigravity-unified`).
///
/// # Errors
/// Returns an error when the OS keyring delete fails.
pub fn keyring_delete() -> Result<(), String> {
    keyring_delete_target(&default_target_name())
}
