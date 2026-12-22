//! Secure API key storage using the OS credential store (matching Electron `keyring.ts` + `vault.ts`).
//! Secrets travel through environment variables / stdin, never CLI argv (macOS `security` excepted),
//! and are never written to `providers.json`, SQLite, documents, or logs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use crate::{AiError, Result};

/// Display name of the OS credential store (shown in Settings → Model APIs).
#[cfg(target_os = "windows")]
pub const KEYCHAIN_NAME: &str = "Windows Credential Manager";
#[cfg(target_os = "macos")]
pub const KEYCHAIN_NAME: &str = "macOS Keychain";
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub const KEYCHAIN_NAME: &str = "Secret Service (libsecret)";

/// Abstract secret vault for provider API keys.
pub trait SecretVault: Send + Sync {
    /// Human-readable vault name shown in Settings.
    fn name(&self) -> &str;
    /// Reads a secret by name, or `None` when not stored.
    fn get(&self, name: &str) -> Result<Option<String>>;
    /// Stores a secret under `name`.
    fn set(&self, name: &str, value: &str) -> Result<()>;
    /// Deletes a stored secret. Missing entries succeed.
    fn delete(&self, name: &str) -> Result<()>;
}

/// Computes the service suffix for a custom data dir so dev runs never collide with installed app keys.
#[must_use]
pub fn home_tag(data_dir: Option<&Path>) -> String {
    use std::fmt::Write as _;
    let Some(dir) = data_dir else {
        return String::new();
    };
    let mut hasher = Sha256::new();
    hasher.update(dir.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let hex = digest.iter().take(4).fold(String::new(), |mut acc, b| {
        let _ = write!(acc, "{b:02x}");
        acc
    });
    format!("-{hex}")
}

/// In-memory vault for tests and headless environments without an OS keyring.
#[derive(Debug, Default)]
pub struct MemoryVault {
    items: Mutex<HashMap<String, String>>,
}

impl MemoryVault {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretVault for MemoryVault {
    fn name(&self) -> &'static str {
        "memory (not saved)"
    }

    fn get(&self, name: &str) -> Result<Option<String>> {
        let map = self
            .items
            .lock()
            .map_err(|_| AiError::Keyring("vault lock poisoned".to_owned()))?;
        Ok(map.get(name).cloned())
    }

    fn set(&self, name: &str, value: &str) -> Result<()> {
        if value.is_empty() {
            return Err(AiError::Keyring("empty credential".to_owned()));
        }
        let mut map = self
            .items
            .lock()
            .map_err(|_| AiError::Keyring("vault lock poisoned".to_owned()))?;
        map.insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<()> {
        let mut map = self
            .items
            .lock()
            .map_err(|_| AiError::Keyring("vault lock poisoned".to_owned()))?;
        map.remove(name);
        Ok(())
    }
}

/// OS keychain vault matching Electron's `KeychainVault` (`archadev:<name>` / service `archadev`).
#[derive(Debug, Clone)]
pub struct KeyringVault {
    service: String,
}

impl KeyringVault {
    #[must_use]
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    #[must_use]
    pub fn for_data_dir(data_dir: Option<&Path>) -> Self {
        Self::new(format!("archadev{}", home_tag(data_dir)))
    }
}

impl Default for KeyringVault {
    fn default() -> Self {
        Self::new("archadev")
    }
}

impl SecretVault for KeyringVault {
    fn name(&self) -> &'static str {
        KEYCHAIN_NAME
    }

    fn get(&self, name: &str) -> Result<Option<String>> {
        os_secret_read(&self.service, name)
    }

    fn set(&self, name: &str, value: &str) -> Result<()> {
        if value.is_empty() {
            return Err(AiError::Keyring("empty credential".to_owned()));
        }
        os_secret_write(&self.service, name, value)
    }

    fn delete(&self, name: &str) -> Result<()> {
        os_secret_delete(&self.service, name)
    }
}

#[cfg(target_os = "windows")]
const WIN_CRED_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class ArchaCred {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct CREDENTIAL { public uint Flags; public uint Type; public string TargetName; public string Comment;
    public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten; public uint CredentialBlobSize; public IntPtr CredentialBlob;
    public uint Persist; public uint AttributeCount; public IntPtr Attributes; public string TargetAlias; public string UserName; }
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredReadW(string t, uint type, uint f, out IntPtr c);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredWriteW(ref CREDENTIAL c, uint f);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredDeleteW(string t, uint type, uint f);
  [DllImport("advapi32.dll")] static extern void CredFree(IntPtr c);
  public static string Read(string t) {
    IntPtr p; if (!CredReadW(t, 1, 0, out p)) { if (Marshal.GetLastWin32Error() == 1168) return "NONE"; throw new Exception("CredRead failed: " + Marshal.GetLastWin32Error()); }
    try { var c = (CREDENTIAL)Marshal.PtrToStructure(p, typeof(CREDENTIAL)); var b = new byte[c.CredentialBlobSize]; Marshal.Copy(c.CredentialBlob, b, 0, b.Length); return Convert.ToBase64String(b); }
    finally { CredFree(p); }
  }
  public static void Write(string t, string user, string b64) {
    var b = Convert.FromBase64String(b64); var mem = Marshal.AllocHGlobal(b.Length);
    try { Marshal.Copy(b, 0, mem, b.Length);
      var c = new CREDENTIAL { Type = 1, TargetName = t, CredentialBlobSize = (uint)b.Length, CredentialBlob = mem, Persist = 2, UserName = user };
      if (!CredWriteW(ref c, 0)) throw new Exception("CredWrite failed: " + Marshal.GetLastWin32Error()); }
    finally { Marshal.FreeHGlobal(mem); }
  }
  public static void Delete(string t) { if (!CredDeleteW(t, 1, 0) && Marshal.GetLastWin32Error() != 1168) throw new Exception("CredDelete failed: " + Marshal.GetLastWin32Error()); }
}
'@
$t = $env:ARCHA_CRED_TARGET
switch ($env:ARCHA_CRED_OP) {
  'read' { [Console]::Out.Write([ArchaCred]::Read($t)) }
  'write' { [ArchaCred]::Write($t, $env:ARCHA_CRED_USER, $env:ARCHA_CRED_B64); [Console]::Out.Write('OK') }
  'delete' { [ArchaCred]::Delete($t); [Console]::Out.Write('OK') }
}
"#;

#[cfg(target_os = "windows")]
fn win_cred(op: &str, service: &str, account: &str, value: Option<&str>) -> Result<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let utf16_bytes: Vec<u8> = WIN_CRED_SCRIPT
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let encoded = STANDARD.encode(utf16_bytes);
    let b64_val = value
        .map(|v| STANDARD.encode(v.as_bytes()))
        .unwrap_or_default();

    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ])
        .env("ARCHA_CRED_OP", op)
        .env("ARCHA_CRED_TARGET", format!("{service}:{account}"))
        .env("ARCHA_CRED_USER", account)
        .env("ARCHA_CRED_B64", b64_val)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| AiError::Keyring(format!("failed to invoke Credential Manager: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("Credential Manager call failed");
        return Err(AiError::Keyring(msg.to_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(target_os = "windows")]
fn os_secret_read(service: &str, account: &str) -> Result<Option<String>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let out = win_cred("read", service, account, None)?;
    if out.is_empty() || out == "NONE" {
        return Ok(None);
    }
    let bytes = STANDARD
        .decode(out)
        .map_err(|e| AiError::Keyring(format!("invalid credential blob: {e}")))?;
    let s = String::from_utf8(bytes)
        .map_err(|e| AiError::Keyring(format!("non-UTF8 credential: {e}")))?;
    Ok(Some(s))
}

#[cfg(target_os = "windows")]
fn os_secret_write(service: &str, account: &str, value: &str) -> Result<()> {
    let _ = win_cred("write", service, account, Some(value))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn os_secret_delete(service: &str, account: &str) -> Result<()> {
    let _ = win_cred("delete", service, account, None)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn os_secret_read(service: &str, account: &str) -> Result<Option<String>> {
    use std::process::Command;
    let output = Command::new("security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .map_err(|e| AiError::Keyring(format!("keychain read failed: {e}")))?;
    if !output.status.success() {
        return Ok(None);
    }
    let s = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok(if s.is_empty() { None } else { Some(s) })
}

#[cfg(target_os = "macos")]
fn os_secret_write(service: &str, account: &str, value: &str) -> Result<()> {
    use std::process::Command;
    let output = Command::new("security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            service,
            "-a",
            account,
            "-w",
            value,
        ])
        .output()
        .map_err(|e| AiError::Keyring(format!("keychain write failed: {e}")))?;
    if !output.status.success() {
        return Err(AiError::Keyring("keychain write failed".to_owned()));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn os_secret_delete(service: &str, account: &str) -> Result<()> {
    use std::process::Command;
    let _ = Command::new("security")
        .args(["delete-generic-password", "-s", service, "-a", account])
        .output();
    Ok(())
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn os_secret_read(service: &str, account: &str) -> Result<Option<String>> {
    use std::process::Command;
    let output = Command::new("secret-tool")
        .args(["lookup", "service", service, "account", account])
        .output()
        .map_err(|e| AiError::Keyring(format!("secret-tool read failed: {e}")))?;
    if !output.status.success() {
        return Ok(None);
    }
    let s = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(if s.is_empty() { None } else { Some(s) })
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn os_secret_write(service: &str, account: &str, value: &str) -> Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("secret-tool")
        .args([
            "store",
            &format!("--label={account}"),
            "service",
            service,
            "account",
            account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AiError::Keyring(format!("secret-tool store failed: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(value.as_bytes())
            .map_err(|e| AiError::Keyring(format!("secret-tool stdin failed: {e}")))?;
    }
    let status = child
        .wait()
        .map_err(|e| AiError::Keyring(format!("secret-tool wait failed: {e}")))?;
    if !status.success() {
        return Err(AiError::Keyring("secret-tool store failed".to_owned()));
    }
    Ok(())
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn os_secret_delete(service: &str, account: &str) -> Result<()> {
    use std::process::Command;
    let _ = Command::new("secret-tool")
        .args(["clear", "service", service, "account", account])
        .output();
    Ok(())
}
