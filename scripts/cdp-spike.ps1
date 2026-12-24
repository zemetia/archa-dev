# Runs the CDP spike scenarios against the live app (docs/blueprint/cdp-spike.md).
#   pwsh scripts/cdp-spike.ps1            # all scenarios, then the restart test for the profile
# Needs: Rust on PATH, pnpm install done, WebView2 runtime. A window opens and is driven for about a minute;
# do not touch the mouse meanwhile (a screen-capture scenario samples pixels). Results: <out>\report-*.md
param(
  [string]$Out = (Join-Path $PSScriptRoot '..\target\cdp-spike')
)
$ErrorActionPreference = 'Continue'  # cargo writes progress to stderr; that is not an error
$Out = [System.IO.Path]::GetFullPath($Out)
$data = Join-Path $Out 'data'
Remove-Item -Recurse -Force $Out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Out | Out-Null
$env:ARCHA_CDP_SPIKE_OUT = $Out
$env:ARCHA_DATA_DIR = $data   # a private data dir: the real one is never touched

Push-Location (Join-Path $PSScriptRoot '..\apps\desktop')
try {
  foreach ($phase in 'all', 'persist-set', 'persist-check') {
    Write-Host "== ARCHA_CDP_SPIKE=$phase"
    $env:ARCHA_CDP_SPIKE = $phase
    cargo tauri dev -- --features cdp-spike
    if ($LASTEXITCODE -ne 0) { Write-Host "phase $phase reported failures (exit $LASTEXITCODE)" }
  }
} finally {
  Pop-Location
  Remove-Item Env:ARCHA_CDP_SPIKE, Env:ARCHA_CDP_SPIKE_OUT, Env:ARCHA_DATA_DIR -ErrorAction SilentlyContinue
}
Get-ChildItem $Out -Filter 'report-*.md' | ForEach-Object { Write-Host "`n--- $($_.Name)"; Get-Content $_ }
