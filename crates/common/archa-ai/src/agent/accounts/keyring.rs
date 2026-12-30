//! OS keyring access for Antigravity's single Google login (`gemini` / `antigravity`).
//! Zero `unsafe`: on Windows we call `powershell.exe` with a constant P/Invoke script and pass
//! all data through environment variables (never argv, never logged).

use std::io::Write;
use std::process::{Command, Stdio};

use base64::Engine as _;

const SERVICE: &str = "gemini";
const ACCOUNT: &str = "antigravity";

#[cfg(windows)]
const WIN_SCRIPT: &str = r#"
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

/// Trait allowing unit tests to fake OS keyring operations without touching the user's machine.
pub trait KeyringBackend: Send + Sync {
    /// Reads the current `agy` keyring entry, or `None` when not signed in.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring cannot be accessed.
    fn read(&self) -> Result<Option<Vec<u8>>, String>;

    /// Writes a saved `agy` credential blob into the OS keyring.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring write fails.
    fn write(&self, blob: &[u8]) -> Result<(), String>;

    /// Removes the `agy` keyring entry.
    ///
    /// # Errors
    /// Returns a readable reason when the OS keyring delete fails.
    fn delete(&self) -> Result<(), String>;
}

/// Real OS keyring backend (`Credential Manager` on Windows, `security` on macOS, `secret-tool` on Linux).
#[derive(Clone, Copy, Debug, Default)]
pub struct OsKeyring;

impl KeyringBackend for OsKeyring {
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        keyring_read()
    }

    fn write(&self, blob: &[u8]) -> Result<(), String> {
        keyring_write(blob)
    }

    fn delete(&self) -> Result<(), String> {
        keyring_delete()
    }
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
fn windows_op(op: &str, blob: Option<&[u8]>) -> Result<String, String> {
    let target = format!("{SERVICE}:{ACCOUNT}");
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
            ("ARCHA_CRED_TARGET", &target),
            ("ARCHA_CRED_USER", ACCOUNT),
            ("ARCHA_CRED_B64", &b64),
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

/// Reads the host's `agy` keyring entry, or `None` when not signed in.
///
/// # Errors
/// Returns an error when the OS keyring tool fails.
pub fn keyring_read() -> Result<Option<Vec<u8>>, String> {
    #[cfg(windows)]
    {
        let out = windows_op("read", None)?;
        if out.is_empty() || out == "NONE" {
            return Ok(None);
        }
        base64::engine::general_purpose::STANDARD
            .decode(out)
            .map(Some)
            .map_err(|e| format!("invalid keyring data: {e}"))
    }
    #[cfg(target_os = "macos")]
    {
        let (code, stdout, _) = run_cmd(
            "security",
            &["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"],
            &[],
            None,
        )?;
        let trimmed = stdout.trim();
        return Ok((code == 0 && !trimmed.is_empty()).then(|| trimmed.as_bytes().to_vec()));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let (code, stdout, _) = run_cmd(
            "secret-tool",
            &["lookup", "service", SERVICE, "account", ACCOUNT],
            &[],
            None,
        )?;
        return Ok((code == 0 && !stdout.is_empty()).then(|| stdout.into_bytes()));
    }
}

/// Writes `blob` to the host's `agy` keyring entry.
///
/// # Errors
/// Returns an error when the blob is empty or the OS keyring write fails.
pub fn keyring_write(blob: &[u8]) -> Result<(), String> {
    if blob.is_empty() {
        return Err("Empty agy credential".to_owned());
    }
    #[cfg(windows)]
    {
        let _ = windows_op("write", Some(blob))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let text = std::str::from_utf8(blob).map_err(|e| format!("invalid UTF-8 blob: {e}"))?;
        let (code, _, stderr) = run_cmd(
            "security",
            &[
                "add-generic-password",
                "-U",
                "-s",
                SERVICE,
                "-a",
                ACCOUNT,
                "-w",
                text,
            ],
            &[],
            None,
        )?;
        if code != 0 {
            return Err(stderr.trim().to_owned());
        }
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let text = std::str::from_utf8(blob).map_err(|e| format!("invalid UTF-8 blob: {e}"))?;
        let (code, _, stderr) = run_cmd(
            "secret-tool",
            &[
                "store",
                "--label=antigravity",
                "service",
                SERVICE,
                "account",
                ACCOUNT,
            ],
            &[],
            Some(text),
        )?;
        if code != 0 {
            return Err(stderr.trim().to_owned());
        }
        return Ok(());
    }
}

/// Deletes the host's `agy` keyring entry.
///
/// # Errors
/// Returns an error when the OS keyring delete fails.
pub fn keyring_delete() -> Result<(), String> {
    #[cfg(windows)]
    {
        let _ = windows_op("delete", None)?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let _ = run_cmd(
            "security",
            &["delete-generic-password", "-s", SERVICE, "-a", ACCOUNT],
            &[],
            None,
        )?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = run_cmd(
            "secret-tool",
            &["clear", "service", SERVICE, "account", ACCOUNT],
            &[],
            None,
        )?;
        return Ok(());
    }
}
