# Auto-Updater & Release Signing Guide (Tauri v2)

ArchaDev Tauri v2 uses [`tauri-plugin-updater`](https://v2.tauri.app/plugin/updater/) to download and verify updates from GitHub Releases (`latest.json`), replacing Electron 1.20.0's `electron-updater` + `latest.yml`.

## How It Works

1. At startup (after a 30s delay) and every 4 hours, `apps/desktop/src/updater.rs` queries:
   `https://github.com/zemetia/archa-dev/releases/latest/download/latest.json`
2. Background check failures (offline, rate limit, missing manifest) are logged quietly and do not interrupt the user.
3. Manual checks (Settings → About → **Check for updates**) show status, errors, release notes, and download progress.
4. `tauri-plugin-updater` **always verifies the minisign Ed25519 signature** of downloaded installers against `plugins.updater.pubkey` in `apps/desktop/tauri.conf.json`. If verification fails, the download is discarded.
5. Updates are automatically **disabled** when:
   - Running a dev/debug build (`cfg!(debug_assertions)`).
   - `ARCHA_DISABLE_UPDATES=1` is set in the environment.
   - `plugins.updater.pubkey` in `apps/desktop/tauri.conf.json` is empty (prevents unsigned or unconfigured builds from attempting updates).

## Generating Signing Keys (One-Time Setup)

> [!CAUTION]
> **Never commit the private key (`*.key`) to git.** Only the public key goes into `apps/desktop/tauri.conf.json` (or `TAURI_SIGNING_PUBLIC_KEY`). `.gitignore` blocks `*.key` and `*.key.enc`.

Run the Tauri CLI signer generator on a trusted machine:

```sh
cargo install tauri-cli --version "^2" --locked
cargo tauri signer generate -w "$HOME/.tauri/archadev.key"
```

*(On Windows PowerShell: `cargo tauri signer generate -w "$env:USERPROFILE\.tauri\archadev.key"`.)*

This creates two files:
- `archadev.key` — **PRIVATE KEY** (keep strictly offline / in your password manager and GitHub Secrets).
- `archadev.key.pub` — **PUBLIC KEY** (safe to publish).

## Configuring GitHub Actions Secrets

In **GitHub → Repo Settings → Secrets and variables → Actions**, add:

| Secret name | Value |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Full contents of `archadev.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The passphrase you entered during key generation (can be empty if none) |
| `TAURI_SIGNING_PUBLIC_KEY` | *(Optional)* Full contents of `archadev.key.pub` if not already committed to `tauri.conf.json` |

## Publishing the Public Key

Preferred option: paste the contents of `archadev.key.pub` into `apps/desktop/tauri.conf.json`:

```json
"plugins": {
  "updater": {
    "pubkey": "<contents of archadev.key.pub>",
    "endpoints": [
      "https://github.com/zemetia/archa-dev/releases/latest/download/latest.json"
    ],
    "windows": {
      "installMode": "passive"
    }
  }
}
```

Alternatively, leave `pubkey` as `""` in git and store it in the `TAURI_SIGNING_PUBLIC_KEY` secret — `.github/workflows/release.yml` injects it at build time and enables `bundle.createUpdaterArtifacts = true`.

## Release Workflow

`.github/workflows/release.yml` runs on tag push (`v*`) or manual `workflow_dispatch`:
- If `TAURI_SIGNING_PRIVATE_KEY` is configured: builds the NSIS installer, signs it (`.sig`), generates `latest.json`, and uploads all artifacts to a draft GitHub Release.
- If `TAURI_SIGNING_PRIVATE_KEY` is not yet configured: still builds an unsigned draft installer without updater artifacts (`latest.json`) and emits a warning.

## Key Rotation

If the private key is compromised or needs rotation:
1. Generate a new keypair with `cargo tauri signer generate`.
2. Ship one transition release signed with the **old** private key that embeds the **new** public key? Note: Tauri v2 validates each update with the embedded single `pubkey`, so existing installs cannot automatically jump to a differently-signed release — communicate a manual reinstall for that transition if rotating keys.
