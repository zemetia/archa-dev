# Rilis & pembaruan otomatis (Tauri v2)

ArchaDev v2 memakai `tauri-plugin-updater`. Tanda tangan minisign selalu diverifikasi terhadap
`plugins.updater.pubkey` di `apps/desktop/tauri.conf.json`; tanda tangan salah ditolak dan unduhan dibuang.

## Cara merilis

1. Naikkan versi (`[workspace.package] version` di `Cargo.toml` + semua `package.json`, lihat commit `chore: bump version`), commit, push, tunggu CI hijau.
2. `git tag vX.Y.Z && git push origin vX.Y.Z`.
3. Workflow `.github/workflows/release.yml` (pemicu: tag `v*`) membangun installer NSIS bertanda tangan dan membuat GitHub Release bertag itu sebagai **prerelease** (bukan draft, bukan latest) berisi installer + `.sig` + `latest.json`.
4. Langkah terakhir menyalin `latest.json` ke release permanen **`tauri-updates`** (dibuat otomatis bila belum ada, ditimpa tiap rilis).

Rilis Tauri sengaja bukan "latest" agar `electron-updater` ArchaDev v1 (membaca `releases/latest`) tidak terganggu.

## Endpoint

`https://github.com/zemetia/archa-dev/releases/download/tauri-updates/latest.json` (tetap, tidak bergantung "latest").
`latest.json` berisi `url` ke aset installer pada release bertag versi itu dan `signature` dari `.sig`.

## Secret yang dibutuhkan (environment `TAURI_KEY` di repo `zemetia/archa-dev`)

Secret disimpan di *environment* `TAURI_KEY` (Settings > Environments), bukan di secret repo; job rilis memakai `environment: TAURI_KEY`.

| Secret | Isi |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | isi kunci privat (`archadev-updater.key`) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | kata sandi kunci |

Kunci publik ada di `tauri.conf.json` (bukan rahasia). `bundle.createUpdaterArtifacts` tetap `false` di repo supaya build lokal tanpa kunci privat jalan; CI menyalakannya lewat `TAURI_CONFIG`. Workflow juga memeriksa bahwa key id tanda tangan `.sig` sama dengan `plugins.updater.pubkey`; bila beda, `latest.json` tidak disalin ke `tauri-updates`. Workflow gagal bila secret kosong (tidak merilis installer tanpa tanda tangan).
Jangan pernah commit kunci privat (`*.key` di-ignore).

## Pembaruan dinonaktifkan bila

build debug, `ARCHA_DISABLE_UPDATES=1`, atau `pubkey` kosong. Cek manual: Pengaturan > About > Updates.

## Bila kunci privat hilang atau bocor

Instalasi lama hanya mempercayai satu `pubkey`, jadi mereka tidak bisa lompat otomatis ke rilis yang ditandatangani kunci baru.
1. `cargo tauri signer generate -w <jalur-aman>` (simpan di password manager, bukan di repo).
2. Ganti secret `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)` dan `pubkey` di `tauri.conf.json`.
3. Rilis versi baru; pengguna lama harus memasang ulang installer baru secara manual (umumkan lewat catatan rilis/situs). Setelah itu pembaruan otomatis berjalan lagi.
