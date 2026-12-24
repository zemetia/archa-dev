# Background Remover Plugin (`background-remover`)

Official first-party ArchaDev plugin for local, on-device background removal. This plugin is **never bundled** in the main app installer; it is downloaded into `<data_dir>/plugins/background-remover/` when the user clicks **Install plugin**.

## Architecture

- Built as a standalone Rust crate producing the `archa-bg-remove` **sidecar executable**.
- Uses `ort` with **`load-dynamic`** so the binary contains **no** ONNX Runtime or DirectML library — `onnxruntime.dll` (and optional `DirectML.dll`) are loaded dynamically at runtime from `<plugin_dir>/runtime/`.
- Communicates with `archa-api` via single-line JSON requests/responses over stdin/stdout (or CLI flags).
- Crash-isolated: mirrors Electron's `ml-host` utility process so a native crash or DirectML GPU hang never takes down the main app or open documents.

## Supported Models

All models use **permissive licenses** suitable for commercial use. Non-commercial models (such as BRIA RMBG) are intentionally excluded.

| ID | Name | License | Input | Precision | Filename | Size (bytes) | Size (MB) | SHA-256 | Source |
|---|---|---|---:|---|---|---:|---:|---|---|
| `birefnet-lite` (default) | BiRefNet Lite | MIT | 1024×1024 | `fp32` | `birefnet-lite.onnx` | 224,005,088 | 224.0 | `5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333` | [onnx-community/BiRefNet_lite-ONNX](https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model.onnx) |
| `birefnet-lite` | BiRefNet Lite | MIT | 1024×1024 | `fp16` | `birefnet-lite-fp16.onnx` | 114,538,221 | 114.5 | `d39b897ceb16ae654c1731f3dba0cf9b368d9cae74b5a57459b455cc8bfec402` | [onnx-community/BiRefNet_lite-ONNX](https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model_fp16.onnx) |
| `birefnet-full` | BiRefNet Full | MIT | 1024×1024 | `fp32` | `birefnet-full.onnx` | 972,666,916 | 972.7 | `58f621f00f5d756097615970a88a791584600dcf7c45b18a0a6267535a1ebd3c` | [onnx-community/BiRefNet-ONNX](https://huggingface.co/onnx-community/BiRefNet-ONNX/resolve/main/onnx/model.onnx) |
| `birefnet-full` | BiRefNet Full | MIT | 1024×1024 | `fp16` | `birefnet-full-fp16.onnx` | 489,666,272 | 489.7 | `3654c741eb80bd926ada8fed1713b506ccf8d30eb1f6487e87eb9f234f33df09` | [onnx-community/BiRefNet-ONNX](https://huggingface.co/onnx-community/BiRefNet-ONNX/resolve/main/onnx/model_fp16.onnx) |
| `modnet` | MODNet Portrait | Apache-2.0 | 512×512 | `fp32` | `modnet.onnx` | 25,888,640 | 25.9 | `07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9` | [Xenova/modnet](https://huggingface.co/Xenova/modnet/resolve/main/onnx/model.onnx) |
| `modnet` | MODNet Portrait | Apache-2.0 | 512×512 | `fp16` | `modnet-fp16.onnx` | 12,984,781 | 13.0 | `25f165da9bfd30830a575f1f0490f1acd995975cb349bc02f3d79332e1fe5cf6` | [Xenova/modnet](https://huggingface.co/Xenova/modnet/resolve/main/onnx/model_fp16.onnx) |
| `modnet` | MODNet Portrait | Apache-2.0 | 512×512 | `uint8` | `modnet-uint8.onnx` | 6,627,048 | 6.6 | `7bad6522b3cde60246e69e234b7786337ef9c88abc790ee5c1aaa6e535b0c61d` | [Xenova/modnet](https://huggingface.co/Xenova/modnet/resolve/main/onnx/model_uint8.onnx) |

## Pipeline

1. **Decode** PNG/JPEG/WebP into straight-alpha RGBA.
2. **Pre-process**: resize to model input size (`FilterType::Triangle`) and normalize RGB to NCHW `[1, 3, H, W]` (`mean`/`std` per model; ImageNet for BiRefNet).
3. **Infer**: ONNX Runtime session loaded dynamically via `ORT_DYLIB_PATH`, with `with_memory_pattern(false)` and `with_arena_allocator(false)` (keeps BiRefNet CPU RSS ~0.5–0.7 GB instead of ~6 GB, ported from Electron `ml-host.ts`). Supports `cpu` (default), `directml` (Windows GPU), and `auto` (tries DirectML then falls back to CPU).
4. **Post-process (full original resolution)**:
   - Sigmoid for logit outputs (BiRefNet); clamp for probability outputs (MODNet).
   - Refuse empty masks (`mean < 2/255`, same as Electron).
   - Bilinear upscale mask to original `(width, height)`.
   - Optional grayscale **guided filter** edge refinement using full-resolution luminance.
   - Soft **threshold** remapping and separable **feather** blur.
   - Optional **foreground color decontamination** on semi-transparent edge pixels.
   - Output straight-alpha **RGBA PNG** (preserving existing transparency) + separate 8-bit grayscale **mask PNG**.

## Build & Package

```powershell
# Run unit tests (no model or ONNX Runtime DLL required)
cargo test --manifest-path plugins/background-remover/Cargo.toml

# Package release artifact, compute SHA-256 digests, and update plugin.json + manifest.rs
.\plugins\background-remover\scripts\package.ps1 `
  -RuntimeDir "<path-to-ort-and-directml-dlls>" `
  -RequireRuntime `
  -UpdateManifest `
  -SyncRustManifest `
  -ReleaseBaseUrl "https://github.com/zemetia/archa-dev/releases/download/plugin-background-remover-v0.1.0"
```

### Automated Release Pipeline

Tagging `plugin-background-remover-v*` (or running the `plugin-background-remover` workflow manually via `workflow_dispatch`) triggers `.github/workflows/plugin-background-remover.yml` on `windows-latest`. It builds `archa-bg-remove.exe`, downloads `onnxruntime.dll` (`Microsoft.ML.OnnxRuntime` matching `ort` `api-27`) and `DirectML.dll` (`Microsoft.AI.DirectML`), computes real SHA-256 digests and exact byte sizes, writes them to `plugin.json` and `crates/common/archa-api/src/plugins/manifest.rs`, verifies every digest is a valid 64-char hex string, and publishes the release assets (`archa-bg-remove-windows-x86_64.exe`, `onnxruntime.dll`, `DirectML.dll`, `plugin.json`, `checksums.json`, `SHA256SUMS.txt`, and the zip archive).
