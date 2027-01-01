# ffmpeg plugin

Encodes Video AI (beta) exports to MP4 (H.264) and GIF. It is **not** bundled in the installer: ArchaDev downloads
`bin/ffmpeg.exe` into `<data_dir>/plugins/ffmpeg/` the first time a video is exported (Settings → Plugins), like the
background remover. `archa-video` also accepts any `ffmpeg` on `PATH`, which is what development machines use.

- Asset: `plugin-ffmpeg-v0.1.0/ffmpeg-windows-x86_64.exe`, a **static** `win64-gpl` build (libx264). Publish it as a
  GitHub release asset, then put its `bytes` and `sha256` into `builtin_manifests` (`crates/common/archa-api/src/plugins/manifest.rs`)
  and `plugin.json`. Until the digest is set, installing fails closed by design.
- License: the build is GPL-3.0-or-later; it runs as a separate process (stdin frames, file out), so ArchaDev itself is
  not linked to it. Ship the license text next to the binary in the release.
