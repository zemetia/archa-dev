//! Endpoint permissions: per-user Windows named-pipe DACL (removing Everyone / Anonymous / Network) and
//! `0600` Unix socket permissions.

use crate::{ApiError, Result};

#[cfg(windows)]
pub(super) fn restrict_pipe(
    server: &tokio::net::windows::named_pipe::NamedPipeServer,
) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_acl::acl::ACL;
    use windows_acl::helper::{current_user, name_to_sid, string_to_sid};

    // FILE_ALL_ACCESS = STANDARD_RIGHTS_REQUIRED (0x000F_0000) | SYNCHRONIZE (0x0010_0000) | 0x1FF.
    const FILE_ALL_ACCESS: u32 = 0x001F_01FF;

    let mut acl = ACL::from_object_handle(server.as_raw_handle().cast(), false)
        .map_err(|code| ApiError::Ipc(format!("failed to read named pipe ACL (win32 {code})")))?;

    // Remove broad groups that Windows' default named-pipe DACL grants read access to.
    for sid_str in ["S-1-1-0", "S-1-5-7", "S-1-5-2"] {
        if let Ok(mut sid) = string_to_sid(sid_str) {
            let _ = acl.remove(sid.as_mut_ptr().cast(), None, None);
        }
    }

    if let Some(user) = current_user()
        && let Ok(mut sid) = name_to_sid(&user, None)
    {
        acl.allow(sid.as_mut_ptr().cast(), false, FILE_ALL_ACCESS)
            .map_err(|code| {
                ApiError::Ipc(format!(
                    "failed to allow current user on pipe ACL (win32 {code})"
                ))
            })?;
    }

    Ok(())
}

#[cfg(windows)]
pub(super) fn pipe_allows_current_user_only(
    server: &tokio::net::windows::named_pipe::NamedPipeServer,
) -> Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_acl::acl::{ACL, AceType};
    use windows_acl::helper::{sid_to_string, string_to_sid};

    let acl = ACL::from_object_handle(server.as_raw_handle().cast(), false)
        .map_err(|code| ApiError::Ipc(format!("failed to inspect pipe ACL (win32 {code})")))?;
    let entries = acl
        .all()
        .map_err(|code| ApiError::Ipc(format!("failed to list pipe ACEs (win32 {code})")))?;
    let everyone = string_to_sid("S-1-1-0")
        .ok()
        .and_then(|mut s| sid_to_string(s.as_mut_ptr().cast()).ok());
    let anon = string_to_sid("S-1-5-7")
        .ok()
        .and_then(|mut s| sid_to_string(s.as_mut_ptr().cast()).ok());
    for entry in entries {
        if entry.entry_type != AceType::AccessAllow {
            continue;
        }
        if let Some(mut sid_ptr) = entry.sid
            && let Ok(sid) = sid_to_string(sid_ptr.as_mut_ptr().cast())
            && (Some(&sid) == everyone.as_ref() || Some(&sid) == anon.as_ref())
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(not(windows))]
pub(super) fn restrict_dir(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| ApiError::Ipc(format!("chmod 0700 {}: {e}", path.display())))?;
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn restrict_socket(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| ApiError::Ipc(format!("chmod 0600 {}: {e}", path.display())))?;
    let mode = std::fs::metadata(path)
        .map_err(|e| ApiError::Ipc(format!("stat {}: {e}", path.display())))?
        .permissions()
        .mode()
        & 0o777;
    if mode != 0o600 {
        return Err(ApiError::Ipc(format!(
            "socket {} permissions are {mode:o}, expected 600",
            path.display()
        )));
    }
    Ok(())
}
