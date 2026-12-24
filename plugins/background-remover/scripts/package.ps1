param(
  [string]$OutDir = "plugins/background-remover/dist",
  [string]$RuntimeDir = "",
  [string]$ManifestPath = "plugins/background-remover/plugin.json",
  [string]$RustManifestPath = "crates/common/archa-api/src/plugins/manifest.rs",
  [string]$ReleaseBaseUrl = "",
  [switch]$SkipBuild,
  [switch]$RequireRuntime,
  [switch]$UpdateManifest,
  [switch]$SyncRustManifest
)

$ErrorActionPreference = "Stop"

New-Item -ItemType Directory -Force -Path $OutDir, "$OutDir/bin", "$OutDir/runtime", "$OutDir/release" | Out-Null

$binDst = "$OutDir/bin/archa-bg-remove.exe"
if (-not $SkipBuild) {
  Write-Host "Building archa-bg-remove sidecar (release, ort load-dynamic)..."
  cargo build --release --manifest-path "plugins/background-remover/Cargo.toml"
  if ($LASTEXITCODE -ne 0) {
    throw "cargo build failed with exit code $LASTEXITCODE"
  }
  $binSrc = "plugins/background-remover/target/release/archa-bg-remove.exe"
  Copy-Item -Force $binSrc $binDst
}

if (-not (Test-Path $binDst)) {
  throw "Missing sidecar binary at $binDst"
}

if ($RuntimeDir -and (Test-Path $RuntimeDir)) {
  if (Test-Path "$RuntimeDir/onnxruntime.dll") {
    Copy-Item -Force "$RuntimeDir/onnxruntime.dll" "$OutDir/runtime/onnxruntime.dll"
  }
  if (Test-Path "$RuntimeDir/DirectML.dll") {
    Copy-Item -Force "$RuntimeDir/DirectML.dll" "$OutDir/runtime/DirectML.dll"
  }
}

if ($RequireRuntime) {
  if (-not (Test-Path "$OutDir/runtime/onnxruntime.dll")) {
    throw "Required runtime library missing: $OutDir/runtime/onnxruntime.dll"
  }
  if (-not (Test-Path "$OutDir/runtime/DirectML.dll")) {
    throw "Required runtime library missing: $OutDir/runtime/DirectML.dll"
  }
}

function Get-FileEntry([string]$path, [string]$rel, [string]$releaseName) {
  $item = Get-Item $path
  $hash = (Get-FileHash -Algorithm SHA256 -Path $path).Hash.ToLowerInvariant()
  if ($hash -notmatch '^[0-9a-f]{64}$') {
    throw "Invalid SHA-256 computed for ${path}: $hash"
  }
  return [PSCustomObject]@{
    path        = $rel
    releaseName = $releaseName
    bytes       = [int64]$item.Length
    sha256      = $hash
  }
}

$entries = @()
$entries += Get-FileEntry $binDst "bin/archa-bg-remove.exe" "archa-bg-remove-windows-x86_64.exe"
Copy-Item -Force $binDst "$OutDir/release/archa-bg-remove-windows-x86_64.exe"

if (Test-Path "$OutDir/runtime/onnxruntime.dll") {
  $entries += Get-FileEntry "$OutDir/runtime/onnxruntime.dll" "runtime/onnxruntime.dll" "onnxruntime.dll"
  Copy-Item -Force "$OutDir/runtime/onnxruntime.dll" "$OutDir/release/onnxruntime.dll"
}
if (Test-Path "$OutDir/runtime/DirectML.dll") {
  $entries += Get-FileEntry "$OutDir/runtime/DirectML.dll" "runtime/DirectML.dll" "DirectML.dll"
  Copy-Item -Force "$OutDir/runtime/DirectML.dll" "$OutDir/release/DirectML.dll"
}

$entryMap = @{}
foreach ($e in $entries) {
  $entryMap[$e.path] = $e
}

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# Write checksums.json (without internal releaseName field for backwards compatibility)
$checksumEntries = $entries | ForEach-Object {
  [PSCustomObject]@{
    path   = $_.path
    bytes  = $_.bytes
    sha256 = $_.sha256
  }
}
$checksumPath = "$OutDir/checksums.json"
[System.IO.File]::WriteAllText($checksumPath, (($checksumEntries | ConvertTo-Json -Depth 4) + "`n"), $utf8NoBom)

# Write SHA256SUMS.txt (standard sha256sum format using release asset filenames)
$sumsLines = $entries | ForEach-Object { "$($_.sha256)  $($_.releaseName)" }
$sumsPath = "$OutDir/SHA256SUMS.txt"
[System.IO.File]::WriteAllText($sumsPath, (($sumsLines -join "`n") + "`n"), $utf8NoBom)

# Update plugin manifest JSON with computed bytes, sha256, and optional release base URL
if (-not (Test-Path $ManifestPath)) {
  throw "Manifest file not found: $ManifestPath"
}
$manifest = Get-Content -Raw -Path $ManifestPath -Encoding UTF8 | ConvertFrom-Json
foreach ($f in $manifest.files) {
  if ($entryMap.ContainsKey($f.path)) {
    $e = $entryMap[$f.path]
    $f.bytes = [int64]$e.bytes
    $f.sha256 = $e.sha256
    if ($ReleaseBaseUrl) {
      $f.url = "$($ReleaseBaseUrl.TrimEnd('/'))/$($e.releaseName)"
    }
  }
}

$manifestJson = ($manifest | ConvertTo-Json -Depth 10) + "`n"
$outManifestPath = "$OutDir/plugin.json"
[System.IO.File]::WriteAllText($outManifestPath, $manifestJson, $utf8NoBom)
Copy-Item -Force $outManifestPath "$OutDir/release/plugin.json"

if ($UpdateManifest) {
  [System.IO.File]::WriteAllText((Resolve-Path $ManifestPath).Path, $manifestJson, $utf8NoBom)
  Write-Host "Updated manifest: $ManifestPath"
}

if ($SyncRustManifest) {
  if (-not (Test-Path $RustManifestPath)) {
    throw "Rust manifest file not found: $RustManifestPath"
  }
  $resolvedRust = (Resolve-Path $RustManifestPath).Path
  $rustText = [System.IO.File]::ReadAllText($resolvedRust, $utf8NoBom)
  foreach ($e in $entries) {
    $escapedPath = [regex]::Escape($e.path)
    $pattern = "(?s)(path:\s*`"$escapedPath`"\.to_owned\(\),.*?bytes:\s*)([0-9_]+)(,\s*sha256:\s*)((?:String::new\(\)|`"[^`"]*`"\.to_owned\(\)))"
    if ($rustText -notmatch $pattern) {
      throw "Could not find PluginFile block for '$($e.path)' in $RustManifestPath"
    }
    $bytesLiteral = ($e.bytes.ToString([System.Globalization.CultureInfo]::InvariantCulture))
    $shaLiteral = "`"$($e.sha256)`".to_owned()"
    $rx = [regex]::new($pattern)
    $rustText = $rx.Replace($rustText, {
      param($m)
      return $m.Groups[1].Value + $bytesLiteral + $m.Groups[3].Value + $shaLiteral
    }, 1)
  }
  [System.IO.File]::WriteAllText($resolvedRust, $rustText, $utf8NoBom)
  Write-Host "Synced Rust manifest: $RustManifestPath"
}

$zipPath = "$OutDir/background-remover-windows-x86_64.zip"
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
Compress-Archive -Path "$OutDir/bin", "$OutDir/runtime", $checksumPath, $sumsPath, $outManifestPath -DestinationPath $zipPath
Copy-Item -Force $zipPath "$OutDir/release/background-remover-windows-x86_64.zip"
Copy-Item -Force $checksumPath "$OutDir/release/checksums.json"
Copy-Item -Force $sumsPath "$OutDir/release/SHA256SUMS.txt"

Write-Host "Packaged: $zipPath"
Write-Host "Checksums: $checksumPath"
Write-Host "SHA256SUMS: $sumsPath"
Write-Host "Release manifest: $outManifestPath"
