param(
  [string]$OutDir = "plugins/background-remover/dist",
  [string]$RuntimeDir = ""
)

$ErrorActionPreference = "Stop"

Write-Host "Building archa-bg-remove sidecar (release, ort load-dynamic)..."
cargo build --release --manifest-path "plugins/background-remover/Cargo.toml"

New-Item -ItemType Directory -Force -Path $OutDir, "$OutDir/bin", "$OutDir/runtime" | Out-Null

$binSrc = "plugins/background-remover/target/release/archa-bg-remove.exe"
$binDst = "$OutDir/bin/archa-bg-remove.exe"
Copy-Item -Force $binSrc $binDst

if ($RuntimeDir -and (Test-Path $RuntimeDir)) {
  Copy-Item -Force "$RuntimeDir/onnxruntime.dll" "$OutDir/runtime/" -ErrorAction SilentlyContinue
  Copy-Item -Force "$RuntimeDir/DirectML.dll" "$OutDir/runtime/" -ErrorAction SilentlyContinue
}

function Get-FileEntry([string]$path, [string]$rel) {
  $item = Get-Item $path
  $hash = (Get-FileHash -Algorithm SHA256 -Path $path).Hash.ToLower()
  return @{
    path   = $rel
    bytes  = $item.Length
    sha256 = $hash
  }
}

$entries = @()
$entries += Get-FileEntry $binDst "bin/archa-bg-remove.exe"
if (Test-Path "$OutDir/runtime/onnxruntime.dll") {
  $entries += Get-FileEntry "$OutDir/runtime/onnxruntime.dll" "runtime/onnxruntime.dll"
}
if (Test-Path "$OutDir/runtime/DirectML.dll") {
  $entries += Get-FileEntry "$OutDir/runtime/DirectML.dll" "runtime/DirectML.dll"
}

$checksumPath = "$OutDir/checksums.json"
$entries | ConvertTo-Json -Depth 4 | Set-Content -Path $checksumPath -Encoding UTF8

$zipPath = "$OutDir/background-remover-windows-x86_64.zip"
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
Compress-Archive -Path "$OutDir/bin", "$OutDir/runtime", $checksumPath -DestinationPath $zipPath

Write-Host "Packaged: $zipPath"
Write-Host "Checksums: $checksumPath"
