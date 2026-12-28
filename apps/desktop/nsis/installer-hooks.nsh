; ArchaDev (Tauri v2) NSIS installer hooks.
; Wired via `bundle.windows.nsis.installerHooks` in apps/desktop/tauri.conf.json.
;
; 1. Explorer context menu ("Open this folder with Archa") on Directory, Directory\Background (%V)
;    and Drive, mirroring v1 (archa-dev/apps/desktop/build/installer.nsh). Uses a unique registry
;    key (`ArchaDevTauri`) so v1 Electron (`ArchaDev`) and v2 can coexist without clobbering each
;    other. Uses SHCTX so it follows the install mode (HKCU for currentUser, HKLM for perMachine).
; 2. Prepends/removes $INSTDIR in HKCU\Environment\Path so the bundled `archa.exe` CLI works from
;    new terminals and takes precedence over any leftover v1 npm shim (`%APPDATA%\npm\archa.cmd`).
;    Uses PowerShell via nsExec (not ReadRegStr) to avoid NSIS_MAX_STRLEN (1024) truncation on long
;    developer PATH values and to preserve REG_EXPAND_SZ entries verbatim.

!define ARCHA_VERB_KEY "ArchaDevTauri"
!define ARCHA_VERB_LABEL "Open this folder with Archa"
!define ARCHA_WM_SETTINGCHANGE 0x001A
!define ARCHA_HWND_BROADCAST 0xffff

!macro archaFolderVerb KEY ARG
  WriteRegStr SHCTX "Software\Classes\${KEY}\shell\${ARCHA_VERB_KEY}" "" "${ARCHA_VERB_LABEL}"
  WriteRegStr SHCTX "Software\Classes\${KEY}\shell\${ARCHA_VERB_KEY}" "Icon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr SHCTX "Software\Classes\${KEY}\shell\${ARCHA_VERB_KEY}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --project "${ARG}"'
!macroend

!macro archaDeleteFolderVerb KEY
  DeleteRegKey SHCTX "Software\Classes\${KEY}\shell\${ARCHA_VERB_KEY}"
!macroend

!macro archaBroadcastEnvChange
  SendMessage ${ARCHA_HWND_BROADCAST} ${ARCHA_WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
!macroend

!macro archaAddToPath
  System::Call 'kernel32::SetEnvironmentVariableW(w "ARCHA_INSTDIR", w "$INSTDIR")'
  nsExec::Exec 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$d = ($$env:ARCHA_INSTDIR).TrimEnd([char]92); if (-not $$d) { exit 0 }; $$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey([string][char]69+[char]110+[char]118+[char]105+[char]114+[char]111+[char]110+[char]109+[char]101+[char]110+[char]116, $$true); if (-not $$k) { exit 0 }; try { $$raw = $$k.GetValue([string][char]80+[char]97+[char]116+[char]104, [string]::Empty, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$parts = @([string]$$raw -split [char]59 | Where-Object { $$_ -and $$_.Trim().Length -gt 0 -and -not $$_.Trim().TrimEnd([char]92).Equals($$d, [System.StringComparison]::OrdinalIgnoreCase) }); $$next = (@($$d) + $$parts) -join [char]59; if ($$next -ne [string]$$raw) { $$k.SetValue([string][char]80+[char]97+[char]116+[char]104, $$next, [Microsoft.Win32.RegistryValueKind]::ExpandString) } } finally { $$k.Close() }"'
  Pop $0
  !insertmacro archaBroadcastEnvChange
!macroend

!macro archaRemoveFromPath
  System::Call 'kernel32::SetEnvironmentVariableW(w "ARCHA_INSTDIR", w "$INSTDIR")'
  nsExec::Exec 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$d = ($$env:ARCHA_INSTDIR).TrimEnd([char]92); if (-not $$d) { exit 0 }; $$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey([string][char]69+[char]110+[char]118+[char]105+[char]114+[char]111+[char]110+[char]109+[char]101+[char]110+[char]116, $$true); if (-not $$k) { exit 0 }; try { $$raw = $$k.GetValue([string][char]80+[char]97+[char]116+[char]104, [string]::Empty, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$parts = @([string]$$raw -split [char]59 | Where-Object { $$_ -and $$_.Trim().Length -gt 0 }); $$kept = @([string[]]$$parts | Where-Object { -not $$_.Trim().TrimEnd([char]92).Equals($$d, [System.StringComparison]::OrdinalIgnoreCase) }); if ($$kept.Count -ne $$parts.Count) { $$k.SetValue([string][char]80+[char]97+[char]116+[char]104, ($$kept -join [char]59), [Microsoft.Win32.RegistryValueKind]::ExpandString) } } finally { $$k.Close() }"'
  Pop $0
  !insertmacro archaBroadcastEnvChange
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro archaFolderVerb "Directory" "%1"
  !insertmacro archaFolderVerb "Directory\Background" "%V"
  !insertmacro archaFolderVerb "Drive" "%1"
  ; Tell Explorer the shell verbs changed.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  !insertmacro archaAddToPath
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; An update runs the old uninstaller first; the new installer writes the keys and PATH again right after.
  ${If} $UpdateMode <> 1
    !insertmacro archaDeleteFolderVerb "Directory"
    !insertmacro archaDeleteFolderVerb "Directory\Background"
    !insertmacro archaDeleteFolderVerb "Drive"
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
    !insertmacro archaRemoveFromPath
  ${EndIf}
!macroend
